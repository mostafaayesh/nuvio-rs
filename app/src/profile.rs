//! Opt-in startup/runtime profiling: `NUVIO_PROFILE=1` appends elapsed marks (with RSS and thread
//! count) to `nuvio-profile.log` under the cache data root. Off by default and near-zero cost.

use std::fs::OpenOptions;
use std::io::Write;
use std::sync::OnceLock;
use std::time::Instant;

static START: OnceLock<Instant> = OnceLock::new();
static ENABLED: OnceLock<bool> = OnceLock::new();

pub fn enabled() -> bool {
    *ENABLED.get_or_init(|| std::env::var_os("NUVIO_PROFILE").is_some())
}

fn status() -> (String, String, String) {
    let text = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let field = |name: &str| {
        text.lines()
            .find(|line| line.starts_with(name))
            .and_then(|line| line.split_whitespace().nth(1))
            .unwrap_or("?")
            .to_owned()
    };
    (field("VmRSS:"), field("VmHWM:"), field("Threads:"))
}

/// Append a timestamped mark. The first call starts the clock (called at the top of `main`).
pub fn mark(label: &str) {
    if !enabled() {
        return;
    }
    let elapsed = START.get_or_init(Instant::now).elapsed().as_millis();
    let (rss, hwm, threads) = status();
    if let Some(root) = crate::cache::data_root() {
        if let Ok(mut file) = OpenOptions::new()
            .create(true)
            .append(true)
            .open(root.join("nuvio-profile.log"))
        {
            let _ = writeln!(
                file,
                "[+{elapsed}ms] {label} | rss={rss}KB hwm={hwm}KB threads={threads}"
            );
        }
    }
}
