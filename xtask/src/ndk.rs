//! The pinned webOS NDK archive: downloaded with the system `curl`, checked against its SHA-256, and
//! kept under the target directory so the next `xtask tv` does not fetch it again. Only the
//! linux-aarch64 asset is pinned: `xtask tv` runs on Linux, and CI builds on ubuntu-24.04-arm.
//! The pin matches the TV firmware ABI (glibc, libstdc++); bump it deliberately, not routinely.

use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

use sha2::{Digest, Sha256};

/// The archive's file name, as published.
pub const NAME: &str = "arm-webos-linux-gnueabi_sdk-buildroot_linux-aarch64.tar.bz2";
/// webosbrew/native-toolchain release `webos-d7ed7ee.6`.
pub const URL: &str = "https://github.com/webosbrew/native-toolchain/releases/download/webos-d7ed7ee.6/arm-webos-linux-gnueabi_sdk-buildroot_linux-aarch64.tar.bz2";
/// SHA-256 of the archive at [`URL`].
pub const SHA256: &str = "45a2d12ff557457d92cde4fddaa77a6f1090fca03adc43bb74397e5e0c379501";

/// The verified archive inside `cache`, downloaded first if it is not there (or does not match).
pub fn fetch(cache: &Path) -> Result<PathBuf, String> {
    fs::create_dir_all(cache).map_err(|error| format!("{}: {error}", cache.display()))?;
    let target = cache.join(NAME);
    if target.is_file() && sha256_of(&target)? == SHA256 {
        return Ok(target);
    }
    let partial = cache.join(format!("{NAME}.partial"));
    let _ = fs::remove_file(&partial);
    eprintln!("==> downloading {URL}");
    let status = Command::new("curl")
        .args([
            "--fail",
            "--location",
            "--retry",
            "3",
            "--silent",
            "--show-error",
            "--output",
        ])
        .arg(&partial)
        .arg(URL)
        .status()
        .map_err(|error| format!("curl: could not start: {error}"))?;
    if !status.success() {
        let _ = fs::remove_file(&partial);
        return Err(format!("curl {URL} failed ({status})"));
    }
    let digest = sha256_of(&partial)?;
    if digest != SHA256 {
        let _ = fs::remove_file(&partial);
        return Err(format!(
            "{NAME}: sha256 {digest} does not match the pinned {SHA256}; the download was discarded"
        ));
    }
    fs::rename(&partial, &target).map_err(|error| format!("{}: {error}", target.display()))?;
    Ok(target)
}

fn sha256_of(path: &Path) -> Result<String, String> {
    let mut file = File::open(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let mut hasher = Sha256::new();
    io::copy(&mut file, &mut hasher).map_err(|error| format!("{}: {error}", path.display()))?;
    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}
