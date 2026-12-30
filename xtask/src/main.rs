//! Repo build tasks. Run from anywhere in the checkout as `cargo xtask <cmd>` (alias in
//! .cargo/config.toml) or `cargo run -p xtask -- <cmd>`.
//!
//! * `check`: `cargo fmt --check`, clippy over every target with `-D warnings`, `cargo test`.
//!   Stops at the first failing step.
//! * `quality [--check | --update-baseline]` print source/artifact metrics; `--check` enforces the
//!   ratchets in `docs/quality-baseline.txt`.
//! * `profile [--debug] [--runs N] [--fresh] [--update-baseline]` build and run the fixed desktop
//!   benchmark (`NUVIO_BENCH=1 NUVIO_PROFILE=1`), print metrics against `docs/profile-baseline.txt`.
//! * `sim [-- ARGS]` build the desktop app and run it with PLXNATIVE_APP_DIR set to pkg/.
//! * `tv [--tvdev]`  armv7 webOS cross build of the workspace; fetches the NDK on first use.
//! * `ipk [--tvdev]` package the `tv` binary as <target>/ipk/<id>_<version>_arm.ipk.
//! * `deploy`        print the ssh and scp commands for $TV_IP. Runs nothing.
//!
//! `tv`, `ipk` and `deploy` need Linux: on Windows, run them inside WSL. Every output honours
//! CARGO_TARGET_DIR (relative values are taken from the workspace root, where cargo runs).

#![forbid(unsafe_code)]

mod ipk;
mod ndk;
mod profile;
mod quality;
mod tv;

use std::env;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

const USAGE: &str = "usage: cargo xtask <check | quality [--check | --update-baseline] | profile [--debug] [--runs N] [--fresh] [--update-baseline] | sim [-- ARGS] | tv [--tvdev] | ipk [--tvdev] | deploy>";

/// The application id: the install directory, the package `Package:` and the binary's own id.
pub const APP_ID: &str = "space.nuviors.webos";
/// The binary name, which is also the `main` of pkg/appinfo.json.
pub const BIN: &str = "nuvio";

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let Some((cmd, rest)) = args.split_first() else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    match dispatch(cmd, rest) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("xtask {cmd}: {message}");
            ExitCode::FAILURE
        }
    }
}

fn dispatch(cmd: &str, rest: &[String]) -> Result<(), String> {
    let root = repo_root()?;
    match cmd {
        "check" => check(&root),
        "quality" => quality::run(&root, &target_dir(&root), rest),
        "profile" => profile::run(&root, &target_dir(&root), rest),
        "sim" => sim(&root, rest),
        "tv" => linux(cmd).and_then(|()| tv::build(&root, rest)),
        "ipk" => linux(cmd).and_then(|()| ipk::package(&root, rest)),
        "deploy" => linux(cmd).and_then(|()| deploy(&root, rest)),
        _ => Err(USAGE.to_string()),
    }
}

/// The workspace root: the first ancestor of CARGO_MANIFEST_DIR whose Cargo.toml declares `[workspace]`.
fn repo_root() -> Result<PathBuf, String> {
    let start = env::var_os("CARGO_MANIFEST_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")));
    start
        .ancestors()
        .find(|dir| declares_workspace(dir))
        .map(Path::to_path_buf)
        .ok_or_else(|| format!("no [workspace] Cargo.toml above {}", start.display()))
}

fn declares_workspace(dir: &Path) -> bool {
    std::fs::read_to_string(dir.join("Cargo.toml"))
        .is_ok_and(|text| text.lines().any(|line| line.trim() == "[workspace]"))
}

/// CARGO_TARGET_DIR as cargo reads it (relative to the root, where cargo runs), else `<root>/target`.
pub fn target_dir(root: &Path) -> PathBuf {
    match env::var_os("CARGO_TARGET_DIR") {
        Some(dir) => root.join(dir),
        None => root.join("target"),
    }
}

/// A cargo command, through the CARGO that `cargo run` exports.
pub fn cargo() -> Command {
    Command::new(env::var_os("CARGO").unwrap_or_else(|| OsString::from("cargo")))
}

/// Run one step with inherited stdio; a failure names the step and its status.
pub fn run(command: &mut Command, label: &str) -> Result<(), String> {
    eprintln!("==> {label}");
    let status = command
        .status()
        .map_err(|error| format!("{label}: could not start: {error}"))?;
    status
        .success()
        .then_some(())
        .ok_or_else(|| format!("{label} failed ({status})"))
}

fn linux(cmd: &str) -> Result<(), String> {
    if cfg!(target_os = "linux") {
        return Ok(());
    }
    Err(format!(
        "`xtask {cmd}` builds for the TV and runs under Linux only: run `cargo xtask {cmd}` inside WSL \
         (wsl -e bash -lc 'cd /mnt/<drive>/<path to the repo> && cargo xtask {cmd}')"
    ))
}

fn check(root: &Path) -> Result<(), String> {
    let steps: [&[&str]; 5] = [
        &["fmt", "--check"],
        &[
            "clippy",
            "--workspace",
            "--all-targets",
            "--",
            "-D",
            "warnings",
        ],
        &[
            "clippy",
            "-p",
            "nuvio-app",
            "--no-default-features",
            "--features",
            "wayland",
            "--all-targets",
            "--",
            "-D",
            "warnings",
        ],
        &["test", "--workspace"],
        &[
            "test",
            "-p",
            "nuvio-app",
            "--no-default-features",
            "--features",
            "wayland",
        ],
    ];
    for step in steps {
        run(
            cargo().args(step).current_dir(root),
            &format!("cargo {}", step.join(" ")),
        )?;
    }
    eprintln!(
        "xtask check: fmt, clippy and tests passed ({} steps)",
        steps.len()
    );
    Ok(())
}

fn sim(root: &Path, rest: &[String]) -> Result<(), String> {
    run(
        cargo().args(["build", "-p", "nuvio-app"]).current_dir(root),
        "cargo build -p nuvio-app",
    )?;
    let exe = target_dir(root)
        .join("debug")
        .join(format!("{BIN}{}", env::consts::EXE_SUFFIX));
    // The `--` that separates xtask's arguments from the app's is ours; drop it.
    let app_args = match rest.first().map(String::as_str) {
        Some("--") => &rest[1..],
        _ => rest,
    };
    run(
        Command::new(&exe)
            .args(app_args)
            .current_dir(root)
            .env("PLXNATIVE_APP_DIR", root.join("pkg")),
        &exe.display().to_string(),
    )
}

/// Print the commands that install the app on the TV at $TV_IP. Executes nothing. The TV is
/// reached as root with the ssh key the machine already has; a password prompt is the normal
/// fallback, and none is printed.
fn deploy(root: &Path, rest: &[String]) -> Result<(), String> {
    if !rest.is_empty() {
        return Err(format!("takes no arguments, got {}", rest.join(" ")));
    }
    let tv = env::var("TV_IP").unwrap_or_else(|_| "<tv-ip>".to_string());
    let app_dir = format!("/media/developer/apps/usr/palm/applications/{APP_ID}");
    let binary = tv::binary_path(root, "release");
    let ipk_name = ipk::file_name(root)?;
    let ipk_path = target_dir(root).join("ipk").join(&ipk_name);
    // The install recipe: luna-send needs a tty, hence `script -qc`.
    let luna = format!(
        r#"ssh root@$TV 'script -qc "luna-send -i -a com.webos.appInstallService luna://com.webos.appInstallService/dev/install \"{{\\\"id\\\":\\\"{APP_ID}\\\",\\\"ipkUrl\\\":\\\"/tmp/{ipk_name}\\\",\\\"subscribe\\\":true}}\"" /dev/null'"#
    );
    println!("# nothing is executed. Run from the repo root.");
    println!("export TV={tv}");
    println!("# the app directory exists only after the ipk is installed once");
    println!("ssh root@$TV 'test -d {app_dir}'");
    println!(
        "# binary: copy beside the running one, then rename (a running app keeps the old inode)"
    );
    println!("scp {} root@$TV:{app_dir}/nuvio.new", binary.display());
    println!("ssh root@$TV 'mv {app_dir}/nuvio.new {app_dir}/{BIN} && chmod 755 {app_dir}/{BIN}'");
    println!("# payload");
    println!("ssh root@$TV 'mkdir -p {app_dir}/fonts/subs'");
    println!("scp pkg/appinfo.json pkg/icon.png pkg/largeIcon.png pkg/splash.png pkg/splash-kit.png pkg/appfont*.ttf pkg/subfont-*.ttf pkg/subscene-*.jpg pkg/*.pem pkg/OFL*.txt root@$TV:{app_dir}/");
    println!("scp pkg/fonts/subs/* root@$TV:{app_dir}/fonts/subs/");
    println!("# first install (or a version bump): the package through appinstalld");
    println!("scp {} root@$TV:/tmp/", ipk_path.display());
    println!("{luna}");
    println!("# verify");
    println!("ssh root@$TV 'cd {app_dir} && md5sum {BIN} appinfo.json'");
    Ok(())
}
