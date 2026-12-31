//! Opt-in profiling: `NUVIO_PROFILE=1` buffers startup/page marks and one aggregate summary
//! (paint CPU times, input-to-frame latency, CPU, RSS/HWM, threads) in memory and writes them to
//! `nuvio-profile.log` under the cache data root at exit. Off by default; disabled hot paths only
//! check a `OnceLock<bool>`.

use std::fs::OpenOptions;
use std::io::Write;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

static START: OnceLock<Instant> = OnceLock::new();
static ENABLED: OnceLock<bool> = OnceLock::new();
static CPU_START: OnceLock<(u64, u64)> = OnceLock::new();
const BINS: usize = 201;
const BIN_MS: f32 = 0.5;

#[derive(Clone)]
struct Stats {
    frames: u64,
    draw_sum_ms: f64,
    draw_max_ms: f32,
    bins: [u32; BINS],
    input_count: u64,
    input_sum_ms: f64,
    input_max_ms: u32,
}

impl Default for Stats {
    fn default() -> Self {
        Self {
            frames: 0,
            draw_sum_ms: 0.0,
            draw_max_ms: 0.0,
            bins: [0; BINS],
            input_count: 0,
            input_sum_ms: 0.0,
            input_max_ms: 0,
        }
    }
}

static STATS: OnceLock<Mutex<Stats>> = OnceLock::new();
static LINES: OnceLock<Mutex<Vec<String>>> = OnceLock::new();

fn stats() -> &'static Mutex<Stats> {
    STATS.get_or_init(|| Mutex::new(Stats::default()))
}

fn lines() -> &'static Mutex<Vec<String>> {
    LINES.get_or_init(|| Mutex::new(Vec::new()))
}

pub fn enabled() -> bool {
    *ENABLED.get_or_init(|| std::env::var_os("NUVIO_PROFILE").is_some())
}

fn status() -> (u64, u64, u64) {
    let text = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let field = |name: &str| -> u64 {
        text.lines()
            .find(|line| line.starts_with(name))
            .and_then(|line| line.split_whitespace().nth(1))
            .and_then(|value| value.parse().ok())
            .unwrap_or(0)
    };
    (field("VmRSS:"), field("VmHWM:"), field("Threads:"))
}

/// User and system CPU milliseconds from `/proc/self/stat` (Linux clock ticks assumed 100 Hz).
fn cpu_ms() -> (u64, u64) {
    let text = std::fs::read_to_string("/proc/self/stat").unwrap_or_default();
    let Some((_, rest)) = text.rsplit_once(')') else {
        return (0, 0);
    };
    let fields: Vec<&str> = rest.split_whitespace().collect();
    let get = |index: usize| -> u64 {
        fields
            .get(index)
            .and_then(|value| value.parse().ok())
            .unwrap_or(0)
    };
    (get(11).saturating_mul(10), get(12).saturating_mul(10))
}

fn write_all(out: &[String]) {
    if let Some(root) = crate::cache::data_root() {
        if let Ok(mut file) = OpenOptions::new()
            .create(true)
            .append(true)
            .open(root.join("nuvio-profile.log"))
        {
            for line in out {
                let _ = writeln!(file, "{line}");
            }
        }
    }
}

/// Buffer a timestamped mark. The first call starts the clock (called at the top of `main`).
pub fn mark(label: &str) {
    if !enabled() {
        return;
    }
    let elapsed = START.get_or_init(Instant::now).elapsed().as_millis();
    let (rss, hwm, threads) = status();
    let (user0, sys0) = *CPU_START.get_or_init(cpu_ms);
    let (user, sys) = cpu_ms();
    let line = format!(
        "[+{elapsed}ms] {label} | cpu={}ms sys={}ms rss={rss}KB hwm={hwm}KB threads={threads}",
        user.saturating_sub(user0),
        sys.saturating_sub(sys0)
    );
    if let Ok(mut lines) = lines().lock() {
        lines.push(line);
    }
}

/// Record one presented frame's paint CPU duration (called from the frame wrapper).
pub fn record_frame(ms: f32) {
    if !enabled() {
        return;
    }
    let _ = CPU_START.get_or_init(cpu_ms);
    let Ok(mut stats) = stats().lock() else {
        return;
    };
    stats.frames += 1;
    stats.draw_sum_ms += f64::from(ms);
    stats.draw_max_ms = stats.draw_max_ms.max(ms);
    let bin = ((ms / BIN_MS) as usize).min(BINS - 1);
    stats.bins[bin] += 1;
}

/// Record the oldest key press's wait to the frame that presented it.
pub fn record_input_latency(ms: u32) {
    if !enabled() {
        return;
    }
    let Ok(mut stats) = stats().lock() else {
        return;
    };
    stats.input_count += 1;
    stats.input_sum_ms += f64::from(ms);
    stats.input_max_ms = stats.input_max_ms.max(ms);
}

fn bin_value(bin: usize) -> f32 {
    if bin >= BINS - 1 {
        100.0
    } else {
        bin as f32 * BIN_MS
    }
}

fn percentile(bins: &[u32; BINS], frames: u64, quantile: f32) -> f32 {
    if frames == 0 {
        return 0.0;
    }
    let target = ((frames as f64) * f64::from(quantile)).ceil() as u64;
    let mut seen = 0u64;
    for (index, count) in bins.iter().enumerate() {
        seen += u64::from(*count);
        if seen >= target {
            return bin_value(index);
        }
    }
    100.0
}

/// Write the aggregate summary at exit (also printed to stderr for CLI runs).
pub fn finalize() {
    if !enabled() {
        return;
    }
    let elapsed_ms = START.get_or_init(Instant::now).elapsed().as_millis() as u64;
    let (rss, hwm, threads) = status();
    let (user, sys) = cpu_ms();
    let (start_user, start_sys) = *CPU_START.get_or_init(cpu_ms);
    let user = user.saturating_sub(start_user);
    let sys = sys.saturating_sub(start_sys);
    let stats = stats()
        .lock()
        .map(|guard| guard.clone())
        .unwrap_or_default();
    let frames = stats.frames.max(1) as f64;
    let avg = if stats.frames == 0 {
        0.0
    } else {
        stats.draw_sum_ms / frames
    };
    let p50 = percentile(&stats.bins, stats.frames, 0.50);
    let p95 = percentile(&stats.bins, stats.frames, 0.95);
    let input_avg = if stats.input_count == 0 {
        0.0
    } else {
        stats.input_sum_ms / stats.input_count as f64
    };
    let cpu_pct = (user + sys) as f64 / elapsed_ms.max(1) as f64 * 100.0;
    let render = nuvio_render::stats();
    let net = crate::cache::net_profile_fields();
    let summary = format!(
        "profile summary: elapsed_ms={elapsed_ms} frames={} \
         paint_cpu_avg_ms={avg:.2} paint_cpu_p50_ms={p50:.1} paint_cpu_p95_ms={p95:.1} \
         paint_cpu_max_ms={:.2} input_count={} input_avg_ms={input_avg:.1} \
         input_max_ms={} cpu_user_ms={user} cpu_sys_ms={sys} cpu_pct={cpu_pct:.1} \
         rss_kb={rss} hwm_kb={hwm} threads={threads} \
         art_uploads={} art_upload_bytes={} live_textures={} live_texture_bytes={} {net}",
        stats.frames,
        stats.draw_max_ms,
        stats.input_count,
        stats.input_max_ms,
        render.art_uploads,
        render.art_upload_bytes,
        render.live_textures,
        render.live_texture_bytes
    );
    eprintln!("{summary}");
    if let Ok(mut lines) = lines().lock() {
        lines.push(summary);
        write_all(&lines);
        lines.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentile_reads_histogram_bins() {
        let mut bins = [0u32; BINS];
        bins[2] = 50;
        bins[10] = 50;
        assert_eq!(percentile(&bins, 100, 0.5), 1.0);
        assert_eq!(percentile(&bins, 100, 0.95), 5.0);
        assert_eq!(percentile(&bins, 0, 0.5), 0.0);
    }

    #[test]
    fn bin_value_clamps_the_overflow_bin() {
        assert_eq!(bin_value(0), 0.0);
        assert_eq!(bin_value(BINS - 1), 100.0);
        assert_eq!(bin_value(BINS + 3), 100.0);
    }
}
