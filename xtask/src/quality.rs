//! `cargo xtask quality`: cheap, deterministic source/artifact metrics plus the app-wide quality
//! baseline gate (`docs/quality-baseline.txt`). No external tools or new dependencies.
//!
//! The heavy static analysers from `ipod-os` remain manual/local tools documented in
//! `docs/QUALITY-BASELINE.md`; this command enforces the portable ratchets in CI:
//! owned-crate `unsafe` occurrences, legacy complexity `#[allow]` attributes, dependency count,
//! and the IPK size budget when an IPK artifact is present.

use std::fs;
use std::path::{Path, PathBuf};

/// Crates written by this repo (the stricter, fully owned surface).
const OWNED_DIRS: &[&str] = &["app/src", "crates/data/src", "xtask/src"];
const BASELINE_FILE: &str = "docs/quality-baseline.txt";
const IPK_TOLERANCE_BYTES: u64 = 65_536;
const COMPLEXITY_LINTS: &[&str] = &[
    "too_many_lines",
    "too_many_arguments",
    "cognitive_complexity",
    "type_complexity",
];

/// Keys written to and compared against the baseline file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Metrics {
    pub rust_files_all: u64,
    pub code_lines_all: u64,
    pub rust_files_owned: u64,
    pub code_lines_owned: u64,
    pub tests_owned: u64,
    pub owned_unsafe: u64,
    pub owned_unwrap: u64,
    pub legacy_complexity_attrs: u64,
    pub lock_packages: u64,
    pub debug_binary_bytes: u64,
    pub release_binary_bytes: u64,
    pub ipk_bytes: u64,
}

#[derive(Clone, Copy, Default)]
struct Counters {
    files: u64,
    code_lines: u64,
    tests: u64,
    unsafe_tokens: u64,
    unwraps: u64,
    complexity_attrs: u64,
}

impl Counters {
    fn add(&mut self, other: Counters) {
        self.files += other.files;
        self.code_lines += other.code_lines;
        self.tests += other.tests;
        self.unsafe_tokens += other.unsafe_tokens;
        self.unwraps += other.unwraps;
        self.complexity_attrs += other.complexity_attrs;
    }
}

fn count_complexity_attrs(text: &str) -> u64 {
    let mut count = 0;
    let mut in_attr = false;
    let mut attr_has_lint = false;
    for raw in text.lines() {
        let line = raw.trim();
        let code = match line.find("//") {
            Some(at) => &line[..at],
            None => line,
        };
        let opens = code.starts_with("#[expect(")
            || code.starts_with("#![expect(")
            || code.starts_with("#[allow(")
            || code.starts_with("#![allow(");
        if in_attr || opens {
            if COMPLEXITY_LINTS
                .iter()
                .any(|lint| code.contains(&format!("clippy::{lint}")))
            {
                attr_has_lint = true;
            }
            in_attr = !code.contains(")]");
            if !in_attr {
                if attr_has_lint {
                    count += 1;
                }
                attr_has_lint = false;
            }
        }
    }
    count
}

fn count_source(text: &str) -> Counters {
    let mut out = Counters {
        files: 1,
        ..Counters::default()
    };
    out.complexity_attrs = count_complexity_attrs(text);
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with("//") {
            continue;
        }
        out.code_lines += 1;
        if line == "#[test]" {
            out.tests += 1;
        }
        let code = match line.find("//") {
            Some(at) => &line[..at],
            None => line,
        };
        out.unsafe_tokens += count_word(code, "unsafe");
        out.unwraps += count_substr(code, ".unwrap()");
    }
    out
}

fn count_word(code: &str, word: &str) -> u64 {
    let mut count = 0;
    let mut start = 0;
    while let Some(found) = code[start..].find(word) {
        let pos = start + found;
        let before = code[..pos].chars().next_back();
        let after = code[pos + word.len()..].chars().next();
        let is_ident = |ch: Option<char>| ch.is_some_and(|c| c.is_alphanumeric() || c == '_');
        if !is_ident(before) && !is_ident(after) {
            count += 1;
        }
        start = pos + word.len();
    }
    count
}

fn count_substr(code: &str, needle: &str) -> u64 {
    code.match_indices(needle).count() as u64
}

fn walk_rs(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk_rs(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
}

fn collect_counters(root: &Path, dirs: &[&str]) -> Counters {
    let mut total = Counters::default();
    let mut files = Vec::new();
    for dir in dirs {
        walk_rs(&root.join(dir), &mut files);
    }
    for file in files {
        if let Ok(text) = fs::read_to_string(&file) {
            total.add(count_source(&text));
        }
    }
    total
}

fn lock_packages(root: &Path) -> u64 {
    fs::read_to_string(root.join("Cargo.lock"))
        .map(|text| {
            text.lines()
                .filter(|line| line.trim() == "[[package]]")
                .count() as u64
        })
        .unwrap_or(0)
}

fn file_size(path: &Path) -> u64 {
    fs::metadata(path).map(|m| m.len()).unwrap_or(0)
}

fn ipk_size(target: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(target.join("ipk")) else {
        return 0;
    };
    entries
        .flatten()
        .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "ipk"))
        .map(|entry| entry.metadata().map(|m| m.len()).unwrap_or(0))
        .max()
        .unwrap_or(0)
}

pub fn collect(root: &Path, target: &Path) -> Metrics {
    let all = collect_counters(root, &["app/src", "crates", "xtask/src"]);
    let owned = collect_counters(root, OWNED_DIRS);
    Metrics {
        rust_files_all: all.files,
        code_lines_all: all.code_lines,
        rust_files_owned: owned.files,
        code_lines_owned: owned.code_lines,
        tests_owned: owned.tests,
        owned_unsafe: owned.unsafe_tokens,
        owned_unwrap: owned.unwraps,
        legacy_complexity_attrs: owned.complexity_attrs,
        lock_packages: lock_packages(root),
        debug_binary_bytes: file_size(&target.join("debug").join("nuvio")),
        release_binary_bytes: file_size(&target.join("release").join("nuvio")),
        ipk_bytes: ipk_size(target),
    }
}

impl Metrics {
    fn pairs(&self) -> [(&'static str, u64); 12] {
        [
            ("rust_files_all", self.rust_files_all),
            ("code_lines_all", self.code_lines_all),
            ("rust_files_owned", self.rust_files_owned),
            ("code_lines_owned", self.code_lines_owned),
            ("tests_owned", self.tests_owned),
            ("owned_unsafe", self.owned_unsafe),
            ("owned_unwrap", self.owned_unwrap),
            ("legacy_complexity_attrs", self.legacy_complexity_attrs),
            ("lock_packages", self.lock_packages),
            ("debug_binary_bytes", self.debug_binary_bytes),
            ("release_binary_bytes", self.release_binary_bytes),
            ("ipk_bytes", self.ipk_bytes),
        ]
    }

    fn from_pairs(pairs: &[(&str, u64)]) -> Metrics {
        let find = |key: &str| pairs.iter().find(|(k, _)| *k == key).map_or(0, |(_, v)| *v);
        Metrics {
            rust_files_all: find("rust_files_all"),
            code_lines_all: find("code_lines_all"),
            rust_files_owned: find("rust_files_owned"),
            code_lines_owned: find("code_lines_owned"),
            tests_owned: find("tests_owned"),
            owned_unsafe: find("owned_unsafe"),
            owned_unwrap: find("owned_unwrap"),
            legacy_complexity_attrs: find("legacy_complexity_attrs"),
            lock_packages: find("lock_packages"),
            debug_binary_bytes: find("debug_binary_bytes"),
            release_binary_bytes: find("release_binary_bytes"),
            ipk_bytes: find("ipk_bytes"),
        }
    }
}

fn parse_baseline(text: &str) -> Metrics {
    let pairs: Vec<(&str, u64)> = text
        .lines()
        .filter_map(|line| {
            let (key, value) = line.split_once('=')?;
            Some((key.trim(), value.trim().parse().ok()?))
        })
        .collect();
    Metrics::from_pairs(&pairs)
}

fn write_baseline(root: &Path, metrics: &Metrics) -> Result<(), String> {
    let mut text = String::from(
        "# Quality baseline ratchets; update deliberately with `cargo xtask quality --update-baseline`.\n",
    );
    for (key, value) in metrics.pairs() {
        text.push_str(&format!("{key}={value}\n"));
    }
    fs::write(root.join(BASELINE_FILE), text)
        .map_err(|error| format!("write {BASELINE_FILE}: {error}"))
}

fn check(base: &Metrics, now: &Metrics) -> Result<(), String> {
    let mut failures = Vec::new();
    let ratchet = |name: &str, old: u64, new: u64, failures: &mut Vec<String>| {
        if new > old {
            failures.push(format!("{name}: {new} > baseline {old}"));
        }
    };
    ratchet(
        "owned_unsafe",
        base.owned_unsafe,
        now.owned_unsafe,
        &mut failures,
    );
    ratchet(
        "legacy_complexity_attrs",
        base.legacy_complexity_attrs,
        now.legacy_complexity_attrs,
        &mut failures,
    );
    ratchet(
        "lock_packages",
        base.lock_packages,
        now.lock_packages,
        &mut failures,
    );
    if base.ipk_bytes > 0 && now.ipk_bytes > 0 {
        let limit = base.ipk_bytes.saturating_add(IPK_TOLERANCE_BYTES);
        if now.ipk_bytes > limit {
            failures.push(format!(
                "ipk_bytes: {} > baseline {} + {IPK_TOLERANCE_BYTES}",
                now.ipk_bytes, base.ipk_bytes
            ));
        }
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "quality ratchet failed:\n  {}\nUpdate deliberately with `cargo xtask quality --update-baseline`.",
            failures.join("\n  ")
        ))
    }
}

pub fn run(root: &Path, target: &Path, args: &[String]) -> Result<(), String> {
    let mut update = false;
    let mut check_only = false;
    for arg in args {
        match arg.as_str() {
            "--update-baseline" => update = true,
            "--check" => check_only = true,
            other => return Err(format!("quality: unknown argument {other}")),
        }
    }
    let metrics = collect(root, target);
    if update {
        write_baseline(root, &metrics)?;
        eprintln!("quality: wrote {BASELINE_FILE}");
        return Ok(());
    }
    let baseline_text = fs::read_to_string(root.join(BASELINE_FILE)).ok();
    let baseline = baseline_text.as_deref().map(parse_baseline);
    println!("{:<26} {:>12} {:>12}", "metric", "now", "baseline");
    for (key, value) in metrics.pairs() {
        let old = baseline
            .as_ref()
            .map(|b| {
                b.pairs()
                    .iter()
                    .find(|(k, _)| *k == key)
                    .map_or(0, |(_, v)| *v)
            })
            .unwrap_or(0);
        println!("{key:<26} {value:>12} {old:>12}");
    }
    if check_only {
        let Some(base) = baseline else {
            return Err(format!(
                "{BASELINE_FILE} missing; run `cargo xtask quality --update-baseline`"
            ));
        };
        check(&base, &metrics)?;
        eprintln!("xtask quality: ratchets passed");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_source_metrics_and_ignores_comments() {
        let counts = count_source(
            "// unsafe\nfn a() {\n    let x = y.unwrap();\n}\n#[test]\nfn b() {}\n#[allow(clippy::too_many_lines)]\nfn c() { unsafe {} }\n",
        );
        assert_eq!(counts.files, 1);
        assert_eq!(counts.code_lines, 7);
        assert_eq!(counts.tests, 1);
        assert_eq!(counts.unsafe_tokens, 1);
        assert_eq!(counts.unwraps, 1);
        assert_eq!(counts.complexity_attrs, 1);
    }

    #[test]
    fn baseline_round_trips_every_metric() {
        let metrics = Metrics {
            rust_files_all: 1,
            code_lines_all: 2,
            rust_files_owned: 3,
            code_lines_owned: 4,
            tests_owned: 5,
            owned_unsafe: 6,
            owned_unwrap: 7,
            legacy_complexity_attrs: 8,
            lock_packages: 9,
            debug_binary_bytes: 10,
            release_binary_bytes: 11,
            ipk_bytes: 12,
        };
        let text: String = metrics
            .pairs()
            .iter()
            .map(|(k, v)| format!("{k}={v}\n"))
            .collect();
        assert_eq!(parse_baseline(&text), metrics);
    }

    #[test]
    fn ratchet_rejects_growth_and_allows_ipk_tolerance() {
        let base = Metrics {
            owned_unsafe: 2,
            legacy_complexity_attrs: 3,
            lock_packages: 4,
            ipk_bytes: 1_000,
            ..Metrics::default()
        };
        let mut now = base.clone();
        assert!(check(&base, &now).is_ok());
        now.owned_unsafe = 3;
        assert!(check(&base, &now).is_err());
        now.owned_unsafe = 2;
        now.ipk_bytes = 1_000 + IPK_TOLERANCE_BYTES;
        assert!(check(&base, &now).is_ok());
        now.ipk_bytes = 1_000 + IPK_TOLERANCE_BYTES + 1;
        assert!(check(&base, &now).is_err());
    }
}
