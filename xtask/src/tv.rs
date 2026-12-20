//! `xtask tv`: the armv7 webOS cross build of the workspace.
//!
//! 1. The NDK. The webOS native toolchain (arm-webos-linux-gnueabi) is expected at `$WEBOS_SDK`,
//!    default `~/webos-ndk/arm-webos-linux-gnueabi_sdk-buildroot`, the path the engine's Makefile
//!    uses. If its gcc is missing, `build/deps.py fetch webos-ndk --asset <host>` downloads and
//!    sha256-checks the archive (cached under <target>/xtask/deps), `tar -xjf` unpacks it beside
//!    that path, and its `relocate-sdk.sh` runs. The toolchain is published for darwin-arm64,
//!    darwin-x86_64 and linux-aarch64 only (no linux-x86_64), so an x86_64 Linux host must
//!    extract the NDK itself and set WEBOS_SDK.
//! 2. The environment. The C compiler and the linker for the armv7 target are engine/ci/arm-cc.py,
//!    the same wrapper the Makefile uses; the ar is the NDK's. The codegen flags are NOT set here:
//!    they live in .cargo/config.toml, and a RUSTFLAGS variable would replace that list wholesale.
//! 3. `cargo build --workspace --exclude xtask --target armv7-unknown-linux-gnueabi --release` (or
//!    `--profile tvdev`), then the path of the binary is printed. xtask is the host build tool; it
//!    links against the host's glibc, which the NDK's older glibc lacks (`getauxval`), so it is left out.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::{cargo, run, target_dir, BIN};

pub const TARGET: &str = "armv7-unknown-linux-gnueabi";

/// The ARMv7 profile for `--tvdev` (the local dev profile), else `release`.
pub fn profile_from(args: &[String]) -> Result<&'static str, String> {
    match args {
        [] => Ok("release"),
        [flag] if flag.as_str() == "--tvdev" => Ok("tvdev"),
        _ => Err(format!(
            "unknown arguments {}; the only option is --tvdev",
            args.join(" ")
        )),
    }
}

/// Where the armv7 binary of `profile` lands under the target directory.
pub fn binary_path(root: &Path, profile: &str) -> PathBuf {
    target_dir(root).join(TARGET).join(profile).join(BIN)
}

/// The NDK root: `$WEBOS_SDK`, else the engine's default location under $HOME.
pub fn sdk_dir() -> Result<PathBuf, String> {
    if let Some(dir) = env::var_os("WEBOS_SDK") {
        return Ok(PathBuf::from(dir));
    }
    let home = env::var_os("HOME").ok_or("HOME is not set and WEBOS_SDK is not given")?;
    Ok(PathBuf::from(home).join("webos-ndk/arm-webos-linux-gnueabi_sdk-buildroot"))
}

/// One tool of the NDK, e.g. `tool(sdk, "gcc")` is `<sdk>/bin/arm-webos-linux-gnueabi-gcc`.
pub fn tool(sdk: &Path, name: &str) -> PathBuf {
    sdk.join("bin")
        .join(format!("arm-webos-linux-gnueabi-{name}"))
}

/// The NDK at `sdk_dir()`, fetched and unpacked if its gcc is not there yet.
pub fn ensure_sdk(root: &Path) -> Result<PathBuf, String> {
    let sdk = sdk_dir()?;
    if tool(&sdk, "gcc").is_file() {
        return Ok(sdk);
    }
    let asset = match env::consts::ARCH {
        "aarch64" => "linux-aarch64",
        arch => {
            return Err(format!(
                "no webOS NDK is published for linux-{arch} (only linux-aarch64, darwin-arm64 and \
                 darwin-x86_64). Build on ubuntu-24.04-arm, or extract the NDK yourself and set \
                 WEBOS_SDK=<its directory>"
            ))
        }
    };
    eprintln!(
        "==> no NDK at {}; fetching webos-ndk ({asset})",
        sdk.display()
    );
    let tarball = fetch_ndk(root, asset)?;
    let parent = sdk
        .parent()
        .ok_or_else(|| format!("WEBOS_SDK={} has no parent directory", sdk.display()))?;
    fs::create_dir_all(parent).map_err(|error| format!("{}: {error}", parent.display()))?;
    run(
        Command::new("tar")
            .arg("-xjf")
            .arg(tarball)
            .arg("-C")
            .arg(parent),
        "tar -xjf webos-ndk",
    )?;
    run(
        Command::new("sh").arg("relocate-sdk.sh").current_dir(&sdk),
        "relocate-sdk.sh",
    )?;
    if !tool(&sdk, "gcc").is_file() {
        return Err(format!(
            "the NDK unpacked, but {} has no bin/arm-webos-linux-gnueabi-gcc; WEBOS_SDK must name the \
             directory the archive creates",
            sdk.display()
        ));
    }
    Ok(sdk)
}

/// The pinned archive for `asset`, fetched and checksummed by build/deps.py (its path on stdout).
fn fetch_ndk(root: &Path, asset: &str) -> Result<PathBuf, String> {
    let cache = target_dir(root).join("xtask").join("deps");
    let output = Command::new("python3")
        .arg(root.join("build/deps.py"))
        .args(["fetch", "webos-ndk", "--asset", asset, "--into"])
        .arg(cache)
        .current_dir(root)
        .stderr(std::process::Stdio::inherit())
        .output()
        .map_err(|error| format!("python3 build/deps.py: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "build/deps.py fetch webos-ndk failed ({})",
            output.status
        ));
    }
    let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if path.is_empty() {
        return Err("build/deps.py printed no path for webos-ndk".to_string());
    }
    Ok(PathBuf::from(path))
}

/// The environment the armv7 cargo build needs: the NDK for the C objects, the wrapper as linker.
fn apply_cross_env(command: &mut Command, root: &Path, sdk: &Path) -> Result<(), String> {
    let arm_cc = root.join("engine/ci/arm-cc.py");
    if !arm_cc.is_file() {
        return Err(format!(
            "{} is missing; it is the C compiler and linker for the armv7 build",
            arm_cc.display()
        ));
    }
    command
        .env("WEBOS_SDK", sdk)
        .env("CC_armv7_unknown_linux_gnueabi", &arm_cc)
        .env("AR_armv7_unknown_linux_gnueabi", tool(sdk, "ar"))
        .env("CARGO_TARGET_ARMV7_UNKNOWN_LINUX_GNUEABI_LINKER", arm_cc);
    Ok(())
}

/// `xtask tv [--tvdev]`: ensure the NDK, then build every workspace member for armv7.
pub fn build(root: &Path, args: &[String]) -> Result<(), String> {
    let profile = profile_from(args)?;
    let sdk = ensure_sdk(root)?;
    let mut command = cargo();
    command.args([
        "build",
        "--workspace",
        "--exclude",
        "xtask",
        "--target",
        TARGET,
        "--features",
        "nuvio-app/wayland",
    ]);
    if profile == "release" {
        command.arg("--release");
    } else {
        command.args(["--profile", profile]);
    }
    command.current_dir(root);
    apply_cross_env(&mut command, root, &sdk)?;
    run(
        &mut command,
        &format!("cargo build --workspace --target {TARGET} ({profile})"),
    )?;
    let binary = binary_path(root, profile);
    if !binary.is_file() {
        return Err(format!(
            "the build finished but {} is missing",
            binary.display()
        ));
    }
    println!("{}", binary.display());
    Ok(())
}
