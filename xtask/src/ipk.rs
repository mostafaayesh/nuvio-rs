//! `xtask ipk [--tvdev]`: package the armv7 binary as a webOS .ipk, reproducibly.
//!
//! An .ipk is a common-format `ar` archive whose members are, in order:
//!   debian-binary   "2.0\n"
//!   control.tar.gz  ./control, the package metadata (opkg reads Installed-Size before unpacking)
//!   data.tar.gz     the payload under usr/palm/applications/<id>/, plus
//!                   usr/palm/packages/<id>/packageinfo.json (the app ids the package owns)
//! The member names are bare: LG's installer looks them up verbatim and GNU ar would append "/",
//! so the container is written here, not by `ar`. Two builds of one commit are byte-identical: the
//! mtime is fixed, the owner is root, entries are sorted, and `gzip -n` writes no name or time.
//! Not carried yet: the localized app titles (pkg/resources/) and the native storage helper, which
//! this workspace does not build.
//!
//! Steps: validate the descriptor, the binary and the payload; stage under <target>/ipk/stage;
//! tar and gzip the two trees with GNU tar and gzip; write the container to <target>/ipk/.

use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{json, Value};

use crate::{run, target_dir, tv, APP_ID, BIN};

/// 2010-01-01T00:00:00Z: the fixed member mtime that keeps two builds of one commit byte-identical.
const EPOCH: u64 = 1_262_304_000;
const PROJECT_URL: &str = "https://github.com/mostafaayesh/nuvio-rs";

/// `xtask ipk`: stage the payload and write `<target>/ipk/<id>_<version>_arm.ipk`.
pub fn package(root: &Path, args: &[String]) -> Result<(), String> {
    let profile = tv::profile_from(args)?;
    let binary = tv::binary_path(root, profile);
    let pkg = root.join("pkg");
    let descriptor = read_json(&pkg.join("appinfo.json"))?;
    let payload = payload_files(&pkg)?;
    check(&descriptor, &payload, &binary)?;
    let sdk = tv::sdk_dir()?;

    let work = target_dir(root).join("ipk");
    let stage = work.join("stage");
    if stage.exists() {
        fs::remove_dir_all(&stage).map_err(|error| io(&stage, error))?;
    }
    let app = stage.join("data/usr/palm/applications").join(APP_ID);
    stage_binary(&binary, &app.join(BIN), &sdk)?;
    for (name, source) in &payload {
        copy(source, &app.join(name), 0o644)?;
    }
    for (source, dest) in license_files(root)? {
        copy(&source, &app.join(dest), 0o644)?;
    }
    let info = serde_json::to_string_pretty(&package_info(&descriptor))
        .map_err(|error| error.to_string())?
        + "\n";
    write_file(
        &stage
            .join("data/usr/palm/packages")
            .join(APP_ID)
            .join("packageinfo.json"),
        &info,
    )?;

    let data = stage.join("data");
    let version = version_of(&descriptor)?;
    let installed_kib = tree_bytes(&data)?.div_ceil(1024);
    write_file(
        &stage.join("ctl/control"),
        &control_text(&version, installed_kib),
    )?;
    tar_gz(&data, &stage.join("data.list"), &stage.join("data.tar.gz"))?;
    tar_gz(
        &stage.join("ctl"),
        &stage.join("ctl.list"),
        &stage.join("control.tar.gz"),
    )?;

    let out = work.join(file_name(root)?);
    write_ar(
        &out,
        &[
            ("debian-binary", b"2.0\n".to_vec()),
            ("control.tar.gz", read(&stage.join("control.tar.gz"))?),
            ("data.tar.gz", read(&stage.join("data.tar.gz"))?),
        ],
    )?;
    println!("{}", out.display());
    eprintln!(
        "xtask ipk: {} payload files, Installed-Size {installed_kib} KiB",
        payload.len()
    );
    Ok(())
}

/// `<id>_<version>_arm.ipk`: the name the package is written and deployed under.
pub fn file_name(root: &Path) -> Result<String, String> {
    let descriptor = read_json(&root.join("pkg/appinfo.json"))?;
    Ok(format!("{APP_ID}_{}_arm.ipk", version_of(&descriptor)?))
}

/// Fail before any byte is staged. The descriptor must name this app and binary, the binary must be a
/// 32-bit little-endian ARM executable, and every file the descriptor refers to must be in the payload.
fn check(descriptor: &Value, payload: &[(String, PathBuf)], binary: &Path) -> Result<(), String> {
    let mut problems = Vec::new();
    if descriptor["id"] != APP_ID {
        problems.push(format!(
            "pkg/appinfo.json has id {}, expected {APP_ID}: the install directory and the app's own id both come from it",
            descriptor["id"]
        ));
    }
    if descriptor["main"] != BIN {
        problems.push(format!(
            "pkg/appinfo.json has main {}, expected {BIN}",
            descriptor["main"]
        ));
    }
    for key in ["icon", "largeIcon", "splashBackground"] {
        if let Some(name) = descriptor[key].as_str() {
            if !payload.iter().any(|(staged, _)| staged == name) {
                problems.push(format!(
                    "pkg/appinfo.json names {name} ({key}), which is not in pkg/"
                ));
            }
        }
    }
    if let Err(problem) = check_arm_elf(binary) {
        problems.push(problem);
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems.join("\n  "))
    }
}

/// The first 20 bytes of an ELF32 little-endian ARM executable: magic, class 1, data 1, machine 40.
fn check_arm_elf(binary: &Path) -> Result<(), String> {
    let mut head = [0u8; 20];
    let mut file = File::open(binary)
        .map_err(|error| format!("{}: {error} (run `cargo xtask tv` first)", binary.display()))?;
    file.read_exact(&mut head)
        .map_err(|error| format!("{}: {error}", binary.display()))?;
    if head[..6] == *b"\x7fELF\x01\x01" && head[18..20] == [0x28, 0] {
        Ok(())
    } else {
        Err(format!(
            "{} is not a little-endian ARM ELF32 executable",
            binary.display()
        ))
    }
}

/// What the app reads from its install directory: the top-level pkg/ files it ships (icons, splash,
/// fonts, subtitle scenes, licence texts, root certificates) and the subtitle faces in fonts/subs/.
fn payload_files(pkg: &Path) -> Result<Vec<(String, PathBuf)>, String> {
    let mut files = Vec::new();
    for path in entries(pkg)? {
        let name = name_of(&path);
        if path.is_file() && keep(&name) {
            files.push((name, path));
        }
    }
    for path in entries(&pkg.join("fonts/subs"))? {
        if path.is_file() {
            files.push((format!("fonts/subs/{}", name_of(&path)), path));
        }
    }
    files.sort();
    Ok(files)
}

fn keep(name: &str) -> bool {
    matches!(
        name,
        "appinfo.json"
            | "icon.png"
            | "largeIcon.png"
            | "splash.png"
            | "splash-kit.png"
            | "OFL.txt"
            | "OFL-subtitle-fonts.txt"
            | "le-roots.pem"
    ) || (name.ends_with(".ttf") && (name.starts_with("appfont") || name.starts_with("subfont-")))
        || (name.starts_with("subscene-") && name.ends_with(".jpg"))
}

/// The binary at mode 0755. The NDK's strip runs on this staged copy only, never on the target output.
fn stage_binary(binary: &Path, dest: &Path, sdk: &Path) -> Result<(), String> {
    copy(binary, dest, 0o755)?;
    let strip = tv::tool(sdk, "strip");
    if strip.is_file() {
        run(
            Command::new(&strip).arg("--strip-unneeded").arg(dest),
            "strip the staged binary",
        )
    } else {
        eprintln!(
            "xtask ipk: {} not found; packaging the binary unstripped",
            strip.display()
        );
        Ok(())
    }
}

/// The licence texts the package carries (LGPL-2.1 §6 wants them beside the binary). LICENSE is
/// required; the others are copied when the repo has them and reported when it does not.
fn license_files(root: &Path) -> Result<Vec<(PathBuf, String)>, String> {
    let license = root.join("LICENSE");
    if !license.is_file() {
        return Err("LICENSE is missing at the repo root".to_string());
    }
    let mut wanted = vec![(license, "licenses/LICENSE".to_string())];
    for name in ["LICENSING.md", "TRADEMARKS.md"] {
        wanted.push((root.join(name), format!("licenses/{name}")));
    }
    wanted.push((
        root.join("THIRD-PARTY-NOTICES.md"),
        "THIRD-PARTY-NOTICES.md".to_string(),
    ));
    let mut found = Vec::new();
    for (source, dest) in wanted {
        if source.is_file() {
            found.push((source, dest));
        } else {
            eprintln!(
                "xtask ipk: {} is not in the repo; not packaged",
                source.display()
            );
        }
    }
    let texts = root.join("licenses");
    if texts.is_dir() {
        for path in entries(&texts)? {
            if path.is_file() {
                let dest = format!("licenses/{}", name_of(&path));
                found.push((path, dest));
            }
        }
    }
    Ok(found)
}

/// The package descriptor: which app ids the package owns and the capabilities they declare.
fn package_info(descriptor: &Value) -> Value {
    json!({
        "app": APP_ID,
        "id": APP_ID,
        "loc_name": descriptor["title"],
        "package_format_version": 2,
        "requiredPermissions": descriptor["requiredPermissions"],
        "vendor": descriptor["vendor"],
        "version": descriptor["version"],
    })
}

fn control_text(version: &str, installed_kib: u64) -> String {
    format!(
        "Package: {APP_ID}\nVersion: {version}\nSection: misc\nPriority: optional\nArchitecture: arm\n\
         Installed-Size: {installed_kib}\nMaintainer: Nuvio ({PROJECT_URL})\nHomepage: {PROJECT_URL}\n\
         License: GPL-3.0-or-later\nDescription: Nuvio - native client for LG webOS TVs\n\
         webOS-Package-Format-Version: 2\nwebOS-Packager-Version: nuvio-xtask/1\n"
    )
}

/// `tar | gzip -n -9` over every member of `dir`, written to `out`. GNU tar with a fixed owner, sorted
/// names and a fixed mtime is reproducible; `gzip -n` leaves out the name and time from its header.
fn tar_gz(dir: &Path, list: &Path, out: &Path) -> Result<(), String> {
    write_file(list, &(members(dir)?.join("\n") + "\n"))?;
    let mut tar = Command::new("tar")
        .args([
            "--sort=name",
            "--owner=0",
            "--group=0",
            "--numeric-owner",
            "--no-recursion",
        ])
        .arg(format!("--mtime=@{EPOCH}"))
        .arg("-C")
        .arg(dir)
        .args(["-cf", "-", "-T"])
        .arg(list)
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|error| format!("tar: {error}"))?;
    let pipe = tar.stdout.take().ok_or("tar: no stdout pipe")?;
    let sink = File::create(out).map_err(|error| io(out, error))?;
    let gzip = Command::new("gzip")
        .args(["-n", "-9", "-c"])
        .stdin(pipe)
        .stdout(sink)
        .status()
        .map_err(|error| format!("gzip: {error}"))?;
    let tar_status = tar.wait().map_err(|error| format!("tar: {error}"))?;
    if tar_status.success() && gzip.success() {
        Ok(())
    } else {
        Err(format!(
            "tar | gzip for {} failed ({tar_status}, {gzip})",
            out.display()
        ))
    }
}

/// The common-format `ar` container: `!<arch>\n`, then per member a 60-byte header and the data, padded
/// to an even length. Names are at most 16 bytes, so there is no long-name table.
fn write_ar(out: &Path, parts: &[(&str, Vec<u8>)]) -> Result<(), String> {
    let mut bytes = b"!<arch>\n".to_vec();
    for (name, data) in parts {
        if name.len() > 16 {
            return Err(format!("ar member {name} is longer than 16 bytes"));
        }
        // Identity and mode are fixed for the same reason the mtime is: a rebuild must not change the bytes.
        let header = format!(
            "{name:<16}{EPOCH:<12}{:<6}{:<6}{:<8}{:<10}`\n",
            0,
            0,
            "100644",
            data.len()
        );
        bytes.extend_from_slice(header.as_bytes());
        bytes.extend_from_slice(data);
        if !data.len().is_multiple_of(2) {
            bytes.push(b'\n');
        }
    }
    fs::write(out, bytes).map_err(|error| io(out, error))
}

/// Every path under `dir`, relative to it, directories included, sorted: the member list for tar.
fn members(dir: &Path) -> Result<Vec<String>, String> {
    fn walk(base: &Path, dir: &Path, out: &mut Vec<String>) -> Result<(), String> {
        for path in entries(dir)? {
            let rel = path.strip_prefix(base).map_err(|error| error.to_string())?;
            out.push(rel.to_string_lossy().into_owned());
            if path.is_dir() {
                walk(base, &path, out)?;
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out)?;
    out.sort();
    Ok(out)
}

/// Bytes of every regular file under `dir`: the figure opkg checks against free space.
fn tree_bytes(dir: &Path) -> Result<u64, String> {
    let mut total = 0;
    for rel in members(dir)? {
        let path = dir.join(rel);
        if path.is_file() {
            total += fs::metadata(&path).map_err(|error| io(&path, error))?.len();
        }
    }
    Ok(total)
}

fn entries(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut paths = Vec::new();
    for entry in fs::read_dir(dir).map_err(|error| io(dir, error))? {
        paths.push(entry.map_err(|error| io(dir, error))?.path());
    }
    paths.sort();
    Ok(paths)
}

fn name_of(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn version_of(descriptor: &Value) -> Result<String, String> {
    descriptor["version"]
        .as_str()
        .filter(|version| !version.is_empty())
        .map(str::to_string)
        .ok_or_else(|| "pkg/appinfo.json has no version".to_string())
}

fn read_json(path: &Path) -> Result<Value, String> {
    let text = fs::read_to_string(path).map_err(|error| io(path, error))?;
    serde_json::from_str(&text).map_err(|error| format!("{}: {error}", path.display()))
}

fn read(path: &Path) -> Result<Vec<u8>, String> {
    fs::read(path).map_err(|error| io(path, error))
}

fn write_file(path: &Path, text: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| io(parent, error))?;
    }
    fs::write(path, text).map_err(|error| io(path, error))
}

fn copy(source: &Path, dest: &Path, mode: u32) -> Result<(), String> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|error| io(parent, error))?;
    }
    fs::copy(source, dest)
        .map_err(|error| format!("{} -> {}: {error}", source.display(), dest.display()))?;
    set_mode(dest, mode)
}

#[cfg(unix)]
fn set_mode(path: &Path, mode: u32) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).map_err(|error| io(path, error))
}

#[cfg(not(unix))]
fn set_mode(path: &Path, _mode: u32) -> Result<(), String> {
    Err(format!(
        "{}: the package modes need a Unix host",
        path.display()
    ))
}

fn io(path: &Path, error: std::io::Error) -> String {
    format!("{}: {error}", path.display())
}
