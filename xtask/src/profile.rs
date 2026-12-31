//! `cargo xtask profile`: build and run the desktop simulator through the fixed benchmark script
//! (`NUVIO_BENCH=1 NUVIO_PROFILE=1`) and print frame/latency/CPU/memory metrics against
//! `docs/profile-baseline.txt`. The desktop simulator needs a display (WSLg under WSL).

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::Path;
use std::process::Command;

const BASELINE: &str = "docs/profile-baseline.txt";

/// Options from the command line; defaults: release build, one benchmark run, persistent
/// benchmark cache under `<target>/profile-cache`.
pub struct Options {
    pub debug: bool,
    pub runs: u32,
    pub fresh: bool,
    pub warm: bool,
    pub fixture: bool,
    pub freeze: bool,
    pub update_baseline: bool,
    pub benchmark_ms: u32,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            debug: false,
            runs: 1,
            fresh: false,
            warm: false,
            fixture: false,
            freeze: false,
            update_baseline: false,
            benchmark_ms: 8500,
        }
    }
}

impl Options {
    pub fn parse(args: &[String]) -> Result<Self, String> {
        let mut options = Self::default();
        let mut index = 0;
        while index < args.len() {
            match args[index].as_str() {
                "--debug" => options.debug = true,
                "--fresh" => options.fresh = true,
                "--warm" => options.warm = true,
                "--fixture" => options.fixture = true,
                "--freeze" => options.freeze = true,
                "--update-baseline" => options.update_baseline = true,
                "--runs" => {
                    index += 1;
                    let value = args.get(index).ok_or("profile: --runs needs a number")?;
                    options.runs = value
                        .parse()
                        .map_err(|_| format!("profile: invalid --runs {value}"))?;
                }
                "--bench-ms" => {
                    index += 1;
                    let value = args
                        .get(index)
                        .ok_or("profile: --bench-ms needs a number")?;
                    options.benchmark_ms = value
                        .parse()
                        .map_err(|_| format!("profile: invalid --bench-ms {value}"))?;
                }
                other => return Err(format!("profile: unknown argument {other}")),
            }
            index += 1;
        }
        Ok(options)
    }
}

pub fn run(root: &Path, target: &Path, args: &[String]) -> Result<(), String> {
    let options = Options::parse(args)?;
    let mut build = crate::cargo();
    build.args(["build", "-p", "nuvio-app"]);
    if !options.debug {
        build.arg("--release");
    }
    crate::run(build.current_dir(root), "cargo build -p nuvio-app")?;
    let profile = if options.debug { "debug" } else { "release" };
    let exe = target
        .join(profile)
        .join(format!("nuvio{}", env::consts::EXE_SUFFIX));
    let cache = target.join("profile-cache");
    if options.warm {
        // Prime the app cache with one unmeasured run, then measure a warm run.
        if cache.exists() {
            fs::remove_dir_all(&cache)
                .map_err(|error| format!("profile: clear cache {}: {error}", cache.display()))?;
        }
        let _ = run_once(root, &exe, &cache, &options)?;
    }
    let samples = (0..options.runs.max(1))
        .map(|_| run_once(root, &exe, &cache, &options))
        .collect::<Result<Vec<_>, _>>()?;
    if options.freeze {
        let fixture = cache.with_file_name("profile-fixture");
        let _ = fs::remove_dir_all(&fixture);
        fs::create_dir_all(&fixture)
            .map_err(|error| format!("profile: create fixture {}: {error}", fixture.display()))?;
        let v1 = cache.join("v1");
        if let Ok(entries) = fs::read_dir(&v1) {
            for entry in entries.flatten() {
                if entry.path().extension().and_then(|e| e.to_str()) == Some("bin") {
                    let _ = fs::copy(entry.path(), fixture.join(entry.file_name()));
                }
            }
        }
        eprintln!("profile: froze cache snapshot to {}", fixture.display());
    }
    let metrics = median_metrics(&samples);
    print_table(&metrics, &load_baseline(root), options.update_baseline);
    if options.update_baseline {
        write_baseline(root, &metrics, &options)?;
        eprintln!("profile: wrote {BASELINE}");
    }
    Ok(())
}

fn run_once(
    root: &Path,
    exe: &Path,
    cache: &Path,
    options: &Options,
) -> Result<BTreeMap<String, f64>, String> {
    // `--fresh` is per run: every sample in a cold suite starts without the app cache.
    if options.fresh && cache.exists() {
        fs::remove_dir_all(cache)
            .map_err(|error| format!("profile: clear cache {}: {error}", cache.display()))?;
    }
    if options.fixture {
        // Deterministic scene: replay the recorded network cache so every run sees identical data
        // and makes no network requests.
        let fixture = cache.with_file_name("profile-fixture");
        let v1 = cache.join("v1");
        fs::create_dir_all(&v1)
            .map_err(|error| format!("profile: create cache {}: {error}", v1.display()))?;
        let entries = fs::read_dir(&fixture)
            .map_err(|error| format!("profile: read fixture {}: {error}", fixture.display()))?;
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("bin") {
                let _ = fs::copy(&path, v1.join(entry.file_name()));
            }
        }
    }
    let log = cache.join("nuvio-profile.log");
    let _ = fs::remove_file(&log);
    let status = Command::new(exe)
        .env("PLXNATIVE_APP_DIR", root.join("pkg"))
        .env("NUVIO_PROFILE", "1")
        .env("NUVIO_BENCH", "1")
        .env("NUVIO_BENCH_MS", options.benchmark_ms.to_string())
        .env("NUVIO_CACHE_DIR", cache)
        .status()
        .map_err(|error| format!("profile: run {}: {error}", exe.display()))?;
    if !status.success() {
        return Err(format!(
            "profile: benchmark exited {status}; the simulator needs a display (WSLg DISPLAY)"
        ));
    }
    let text = fs::read_to_string(&log)
        .map_err(|error| format!("profile: read {}: {error}", log.display()))?;
    parse_log(&text).ok_or_else(|| "profile: no summary line in nuvio-profile.log".to_string())
}

fn parse_log(text: &str) -> Option<BTreeMap<String, f64>> {
    let mut metrics = BTreeMap::new();
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("profile summary: ") {
            parse_summary(rest, &mut metrics);
        } else if let Some(rest) = line.strip_prefix("[+") {
            parse_mark(rest, &mut metrics);
        }
    }
    metrics.contains_key("elapsed_ms").then_some(metrics)
}

fn parse_summary(rest: &str, metrics: &mut BTreeMap<String, f64>) {
    for token in rest.split_whitespace() {
        let Some((key, value)) = token.split_once('=') else {
            continue;
        };
        if let Ok(value) = value.parse::<f64>() {
            metrics.insert(key.to_string(), value);
        }
    }
}

fn parse_mark(rest: &str, metrics: &mut BTreeMap<String, f64>) {
    let Some((ms, label)) = rest.split_once("ms] ") else {
        return;
    };
    let Ok(ms) = ms.parse::<f64>() else {
        return;
    };
    if label.contains("first frame drawn") {
        metrics.insert("first_frame_ms".to_string(), ms);
    } else if label.contains("splash done") {
        metrics.insert("splash_done_ms".to_string(), ms);
    }
}

fn median_metrics(samples: &[BTreeMap<String, f64>]) -> BTreeMap<String, f64> {
    let mut keys: Vec<&String> = samples.iter().flat_map(|sample| sample.keys()).collect();
    keys.sort();
    keys.dedup();
    let mut out = BTreeMap::new();
    for key in keys {
        let mut values: Vec<f64> = samples
            .iter()
            .filter_map(|sample| sample.get(key).copied())
            .collect();
        if values.is_empty() {
            continue;
        }
        values.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let middle = values.len() / 2;
        let median = if values.len().is_multiple_of(2) {
            (values[middle - 1] + values[middle]) / 2.0
        } else {
            values[middle]
        };
        out.insert(key.clone(), median);
    }
    out
}

fn load_baseline(root: &Path) -> BTreeMap<String, f64> {
    let mut metrics = BTreeMap::new();
    let path = root.join(BASELINE);
    let Ok(text) = fs::read_to_string(path) else {
        return metrics;
    };
    for line in text.lines() {
        if let Some((key, value)) = line.split_once('=') {
            if let Ok(value) = value.trim().parse::<f64>() {
                metrics.insert(key.trim().to_string(), value);
            }
        }
    }
    metrics
}

fn write_baseline(
    root: &Path,
    metrics: &BTreeMap<String, f64>,
    options: &Options,
) -> Result<(), String> {
    let mut text = format!(
        "# Profile baseline: host SDL simulator ({profile}, llvmpipe), runs={runs}, fresh={fresh}, warm={warm}; median of runs; update deliberately.\n",
        profile = if options.debug { "debug" } else { "release" },
        runs = options.runs.max(1),
        fresh = options.fresh,
        warm = options.warm,
    );
    for (key, value) in metrics {
        text.push_str(&format!("{key}={value:.3}\n"));
    }
    fs::write(root.join(BASELINE), text)
        .map_err(|error| format!("profile: write {BASELINE}: {error}"))
}

fn print_table(now: &BTreeMap<String, f64>, baseline: &BTreeMap<String, f64>, updating: bool) {
    println!(
        "{:<20} {:>14} {:>14} {:>10}",
        "metric", "now", "baseline", "delta"
    );
    for (key, value) in now {
        let old = baseline.get(key).copied();
        let delta = old.map(|old| {
            if old.abs() < f64::EPSILON {
                0.0
            } else {
                (value - old) / old * 100.0
            }
        });
        let old_text = old.map(|v| format!("{v:.2}")).unwrap_or_else(|| "-".into());
        let delta_text = delta
            .map(|d| format!("{d:+.1}%"))
            .unwrap_or_else(|| "-".into());
        println!("{key:<20} {value:>14.2} {old_text:>14} {delta_text:>10}");
    }
    if baseline.is_empty() && !updating {
        println!("(no baseline yet; run `cargo xtask profile --update-baseline`)");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_summary_and_startup_marks() {
        let log = "[+120ms] sdl: first frame drawn | rss=1KB\n\
                   [+1600ms] home: splash done | rss=2KB\n\
                   profile summary: elapsed_ms=8500 frames=20 paint_cpu_avg_ms=1.50 input_max_ms=7\n";
        let metrics = parse_log(log).expect("summary");
        assert_eq!(metrics.get("elapsed_ms"), Some(&8500.0));
        assert_eq!(metrics.get("paint_cpu_avg_ms"), Some(&1.5));
        assert_eq!(metrics.get("first_frame_ms"), Some(&120.0));
        assert_eq!(metrics.get("splash_done_ms"), Some(&1600.0));
    }

    #[test]
    fn median_uses_the_middle_of_even_runs() {
        let samples = vec![
            BTreeMap::from([("x".to_string(), 1.0)]),
            BTreeMap::from([("x".to_string(), 2.0)]),
            BTreeMap::from([("x".to_string(), 4.0)]),
            BTreeMap::from([("x".to_string(), 6.0)]),
        ];
        assert_eq!(median_metrics(&samples).get("x"), Some(&3.0));
    }

    #[test]
    fn median_takes_the_middle_sample() {
        let samples = vec![
            BTreeMap::from([("x".to_string(), 1.0)]),
            BTreeMap::from([("x".to_string(), 3.0)]),
            BTreeMap::from([("x".to_string(), 2.0)]),
        ];
        assert_eq!(median_metrics(&samples).get("x"), Some(&2.0));
    }

    #[test]
    fn options_parse_and_reject_unknown() {
        let options = Options::parse(&[
            "--debug".into(),
            "--runs".into(),
            "3".into(),
            "--fresh".into(),
        ])
        .expect("options");
        assert!(options.debug && options.fresh && options.runs == 3);
        assert!(Options::parse(&["--nope".into()]).is_err());
    }
}
