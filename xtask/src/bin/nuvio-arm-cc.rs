//! `nuvio-arm-cc`: the C compiler and linker driver for the armv7 webOS build.
//!
//! Cargo runs it as `CC` and as the linker. Every argument goes to the NDK's gcc, which is
//! `$WEBOS_SDK/bin/arm-webos-linux-gnueabi-gcc`. A link (an `-o` with no `-c`, `-S` or `-E`) also
//! runs with `-tno-glibc-polyfill` and a map file, and its output is accepted only when neither the
//! map nor the input trace names the glibc-polyfills archive. The evidence is written beside the
//! output as `<output>.link.map`, `<output>.link.trace` and `<output>.link.json` (a receipt that
//! binds the ELF, map and trace by SHA-256).

#![forbid(unsafe_code)]

use std::env;
use std::ffi::OsString;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Output};

use sha2::{Digest, Sha256};

/// The byte patterns a link must never contain (matched case-insensitively).
const FORBIDDEN: [&str; 4] = [
    "libglibc_polyfills",
    "libglibc-polyfills",
    "_getauxval_polyfill",
    "glibc_polyfills_init",
];

fn main() -> ExitCode {
    match drive() {
        Ok(code) => code,
        Err(message) => {
            eprintln!("nuvio-arm-cc: {message}");
            ExitCode::FAILURE
        }
    }
}

fn drive() -> Result<ExitCode, String> {
    let gcc = gcc_path()?;
    let args: Vec<OsString> = env::args_os().skip(1).collect();
    if !is_link(&args) {
        let status = Command::new(&gcc)
            .args(&args)
            .status()
            .map_err(|error| format!("{}: {error}", gcc.display()))?;
        return Ok(exit_code(status.code()));
    }
    link(&gcc, &args)
}

fn gcc_path() -> Result<PathBuf, String> {
    let sdk = match env::var_os("WEBOS_SDK") {
        Some(dir) => PathBuf::from(dir),
        None => {
            let home = env::var_os("HOME").ok_or("neither WEBOS_SDK nor HOME is set")?;
            PathBuf::from(home).join("webos-ndk/arm-webos-linux-gnueabi_sdk-buildroot")
        }
    };
    let gcc = sdk.join("bin").join("arm-webos-linux-gnueabi-gcc");
    if !gcc.is_file() {
        return Err(format!("no NDK compiler at {}", gcc.display()));
    }
    Ok(gcc)
}

fn is_link(args: &[OsString]) -> bool {
    let has = |flag: &str| args.iter().any(|arg| arg == flag);
    has("-o") && !has("-c") && !has("-S") && !has("-E")
}

fn link(gcc: &Path, args: &[OsString]) -> Result<ExitCode, String> {
    let position = args
        .iter()
        .position(|arg| arg == "-o")
        .ok_or("the link has no -o")?;
    let output = env::current_dir()
        .map_err(|error| error.to_string())?
        .join(args.get(position + 1).ok_or("-o has no output path")?);
    let map = suffixed(&output, ".link.map");
    let trace = suffixed(&output, ".link.trace");
    let receipt = suffixed(&output, ".link.json");
    for path in [&map, &trace, &receipt] {
        let _ = fs::remove_file(path);
    }

    let mut map_flag = OsString::from("-Wl,-Map=");
    map_flag.push(&map);
    map_flag.push(",--cref,-t");
    let result = Command::new(gcc)
        .args(args)
        .arg("-tno-glibc-polyfill")
        .arg(map_flag)
        .output()
        .map_err(|error| format!("{}: {error}", gcc.display()))?;
    relay(&result)?;

    let mut trace_bytes = result.stdout.clone();
    trace_bytes.extend_from_slice(&result.stderr);
    fs::write(&trace, &trace_bytes).map_err(|error| format!("{}: {error}", trace.display()))?;
    if !result.status.success() {
        return Ok(exit_code(result.status.code()));
    }

    let link_map = fs::read(&map).map_err(|error| format!("{}: {error}", map.display()))?;
    if let Err(reason) = check_inputs(&link_map, &trace_bytes) {
        eprintln!("nuvio-arm-cc: evidence rejected: {reason}");
        return Ok(ExitCode::FAILURE);
    }
    let elf = fs::read(&output).map_err(|error| format!("{}: {error}", output.display()))?;
    if !elf.starts_with(b"\x7fELF") {
        eprintln!("nuvio-arm-cc: evidence rejected: link output is not ELF");
        return Ok(ExitCode::FAILURE);
    }

    let compiler = fs::canonicalize(gcc).map_err(|error| format!("{}: {error}", gcc.display()))?;
    let compiler = fs::read(compiler).map_err(|error| error.to_string())?;
    let record = serde_json::json!({
        "schema": 1,
        "elf_sha256": sha256_hex(&elf),
        "map_sha256": sha256_hex(&link_map),
        "trace_sha256": sha256_hex(&trace_bytes),
        "compiler_sha256": sha256_hex(&compiler),
        "archive_excluded": true,
    });
    let text = serde_json::to_string_pretty(&record).map_err(|error| error.to_string())?;
    fs::write(&receipt, format!("{text}\n"))
        .map_err(|error| format!("{}: {error}", receipt.display()))?;
    Ok(ExitCode::SUCCESS)
}

/// The map and trace must be real GNU linker output and must not name the forbidden archive.
fn check_inputs(link_map: &[u8], trace: &[u8]) -> Result<(), String> {
    if link_map.trim_ascii().is_empty() || trace.trim_ascii().is_empty() {
        return Err("missing linker map or input trace".into());
    }
    for data in [link_map, trace] {
        let lower = String::from_utf8_lossy(data).to_ascii_lowercase();
        if FORBIDDEN.iter().any(|needle| lower.contains(needle)) {
            return Err("forbidden glibc-polyfills input/member".into());
        }
    }
    if !link_map.windows(5).any(|window| window == b"LOAD ") {
        return Err("not a GNU linker input map".into());
    }
    Ok(())
}

/// Forward a captured child's output to our own streams, as the child would have written it.
fn relay(result: &Output) -> Result<(), String> {
    io::stdout()
        .write_all(&result.stdout)
        .and_then(|()| io::stderr().write_all(&result.stderr))
        .map_err(|error| error.to_string())
}

fn suffixed(output: &Path, suffix: &str) -> PathBuf {
    let mut name = output.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn exit_code(code: Option<i32>) -> ExitCode {
    ExitCode::from(code.and_then(|code| u8::try_from(code).ok()).unwrap_or(1))
}
