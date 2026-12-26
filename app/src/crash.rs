//! Crash diagnostics for the television build: the launcher discards stderr, so panic messages,
//! backtraces and page breadcrumbs are appended to a writable file under the cache data root.

use std::fs::OpenOptions;
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static PANIC_LOGGED: AtomicBool = AtomicBool::new(false);

pub fn log(line: &str) {
    let Some(root) = crate::cache::data_root() else {
        return;
    };
    let Ok(mut file) = OpenOptions::new()
        .create(true)
        .append(true)
        .open(root.join("nuvio-crash.log"))
    else {
        return;
    };
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let _ = writeln!(file, "[{secs}] {line}");
}

pub fn install_panic_logger() {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if !PANIC_LOGGED.swap(true, Ordering::Relaxed) {
            let location = info
                .location()
                .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
                .unwrap_or_default();
            log(&format!(
                "PANIC at {location}: {info}\n{}",
                std::backtrace::Backtrace::force_capture()
            ));
        }
        default(info);
    }));
}
