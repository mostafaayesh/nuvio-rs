//! TorBox UI state and background workers.
//!
//! The screen thread never blocks on the network: actions set a model state, spawn a worker, and
//! bump `revision`; the host loop notices the revision, calls `Dispatcher::store_changed`, and the
//! screen invalidates its frame.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use nuvio_data::{
    DeviceAuthPoll, DeviceAuthStart, TorBoxClient, TorBoxError, TorBoxUser, TorrentInfo,
};

const SIGN_IN_DEADLINE: Duration = Duration::from_secs(600);

/// An owned snapshot the screen draws from without holding the model lock.
pub struct PageSnapshot {
    pub status: Status,
    pub user: Option<TorBoxUser>,
    pub library: Vec<(String, Option<String>)>,
    pub note: Option<String>,
    pub error: Option<String>,
    pub labels: &'static [&'static str],
}

pub type Shared = Arc<Mutex<TorBoxModel>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Home,
    TorBox,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    SignedOut,
    Starting,
    Checking,
    Awaiting { start: DeviceAuthStart },
    SignedIn,
}

pub struct TorBoxModel {
    pub page: Page,
    pub status: Status,
    pub user: Option<TorBoxUser>,
    pub library: Vec<TorrentInfo>,
    pub note: Option<String>,
    pub error: Option<String>,
    pub selected: Option<u32>,
    pub revision: u64,
    api_key: Option<String>,
    cancel: Arc<AtomicBool>,
}

impl TorBoxModel {
    fn bump(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }
}

fn lock(shared: &Shared) -> MutexGuard<'_, TorBoxModel> {
    shared
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Build the shared model and start validating a saved key, if one exists.
pub fn new_shared() -> Shared {
    let saved = load_key();
    let page = if std::env::var_os("NUVIO_OPEN_TORBOX").is_some() {
        Page::TorBox
    } else {
        Page::Home
    };
    let mut model = TorBoxModel {
        page,
        status: Status::SignedOut,
        user: None,
        library: Vec::new(),
        note: None,
        error: None,
        selected: None,
        revision: 0,
        api_key: None,
        cancel: Arc::new(AtomicBool::new(false)),
    };
    if let Some(key) = saved {
        model.status = Status::Checking;
        model.note = Some("Checking your TorBox account…".into());
        model.api_key = Some(key.clone());
        let shared = Arc::new(Mutex::new(model));
        let cancel = lock(&shared).cancel.clone();
        spawn_validate(shared.clone(), key, cancel);
        shared
    } else {
        Arc::new(Mutex::new(model))
    }
}

pub fn action_labels(model: &TorBoxModel) -> &'static [&'static str] {
    match model.status {
        Status::SignedOut => &["Sign in with TorBox"],
        Status::Starting | Status::Checking | Status::Awaiting { .. } => &["Cancel"],
        Status::SignedIn => &["Refresh library", "Sign out"],
    }
}

pub fn on_action(shared: &Shared, index: u32) {
    let status = {
        let model = lock(shared);
        if model.page != Page::TorBox {
            return;
        }
        model.status.clone()
    };
    match status {
        Status::SignedOut => {
            if index == 0 {
                start_sign_in(shared);
            }
        }
        Status::Starting | Status::Checking | Status::Awaiting { .. } => {
            if index == 0 {
                cancel(shared);
            }
        }
        Status::SignedIn => match index {
            0 => refresh_library(shared),
            1 => sign_out(shared),
            _ => {}
        },
    }
}

/// Enter the TorBox page / leave it. Focus is reconciled by the engine; this only changes state.
pub fn open(shared: &Shared) {
    let mut model = lock(shared);
    if model.page != Page::TorBox {
        model.page = Page::TorBox;
        model.selected = None;
        model.bump();
    }
}

pub fn back(shared: &Shared) -> bool {
    let mut model = lock(shared);
    if model.page == Page::Home {
        return false;
    }
    model.cancel.store(true, Ordering::Relaxed);
    model.cancel = Arc::new(AtomicBool::new(false));
    model.page = Page::Home;
    model.selected = None;
    model.bump();
    true
}

pub fn start_sign_in(shared: &Shared) {
    let cancel = {
        let mut model = lock(shared);
        model.cancel.store(true, Ordering::Relaxed);
        let cancel = Arc::new(AtomicBool::new(false));
        model.cancel = cancel.clone();
        model.status = Status::Starting;
        model.user = None;
        model.library.clear();
        model.note = Some("Starting TorBox sign-in…".into());
        model.error = None;
        model.api_key = None;
        model.bump();
        cancel
    };
    let shared = shared.clone();
    thread::spawn(move || run_sign_in(shared, cancel));
}

fn run_sign_in(shared: Shared, cancel: Arc<AtomicBool>) {
    let client = TorBoxClient::net(None);
    let start = match client.start_device_auth("Nuvio") {
        Ok(start) => start,
        Err(error) => {
            finish_error(
                &shared,
                &cancel,
                format!("Could not start TorBox sign-in: {}", describe(&error)),
            );
            return;
        }
    };
    {
        let mut model = lock(&shared);
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        model.status = Status::Awaiting {
            start: start.clone(),
        };
        model.note = Some("Waiting for you to authorize this TV…".into());
        model.bump();
    }

    let deadline = Instant::now() + SIGN_IN_DEADLINE;
    let mut interval = start.interval_seconds.clamp(1, 15);
    loop {
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        if Instant::now() >= deadline {
            finish_error(
                &shared,
                &cancel,
                "TorBox sign-in timed out. Start again.".into(),
            );
            return;
        }
        if !sleep_cancellable(Duration::from_secs(interval), &cancel) {
            return;
        }
        match client.poll_device_auth(&start.device_code) {
            Ok(DeviceAuthPoll::Authorized { access_token }) => {
                finish_authorized(&shared, &cancel, &access_token);
                return;
            }
            Ok(DeviceAuthPoll::Pending) => {}
            Ok(DeviceAuthPoll::SlowDown { interval_seconds }) => {
                interval = interval_seconds.unwrap_or(interval + 5).clamp(1, 30);
            }
            Ok(DeviceAuthPoll::Expired) => {
                finish_error(&shared, &cancel, "TorBox code expired. Start again.".into());
                return;
            }
            Ok(DeviceAuthPoll::Denied) => {
                finish_error(&shared, &cancel, "TorBox sign-in was denied.".into());
                return;
            }
            Ok(DeviceAuthPoll::Failed { message }) => {
                let message = message.unwrap_or_else(|| "TorBox sign-in failed.".into());
                finish_error(&shared, &cancel, message);
                return;
            }
            Err(_) => {
                // A poll that never reached TorBox says nothing about the code; keep the code
                // visible and retry until the deadline.
            }
        }
    }
}

fn finish_authorized(shared: &Shared, cancel: &AtomicBool, access_token: &str) {
    let client = TorBoxClient::net(Some(access_token));
    let user = match client.me() {
        Ok(user) => user,
        Err(error) => {
            finish_error(
                shared,
                cancel,
                format!("TorBox sign-in failed: {}", describe(&error)),
            );
            return;
        }
    };
    if cancel.load(Ordering::Relaxed) {
        return;
    }
    let saved = save_key(access_token);
    let library_result = client.list_torrents();
    let mut model = lock(shared);
    if cancel.load(Ordering::Relaxed) {
        return;
    }
    model.api_key = Some(access_token.to_owned());
    model.user = Some(user);
    model.status = Status::SignedIn;
    model.note = None;
    model.error = if saved {
        None
    } else {
        Some("Signed in, but the key could not be saved on this TV.".into())
    };
    apply_library(&mut model, library_result);
    model.bump();
}

fn finish_error(shared: &Shared, cancel: &AtomicBool, message: String) {
    if cancel.load(Ordering::Relaxed) {
        return;
    }
    let mut model = lock(shared);
    model.status = Status::SignedOut;
    model.note = None;
    model.error = Some(message);
    model.user = None;
    model.library.clear();
    model.bump();
}

fn spawn_validate(shared: Shared, key: String, cancel: Arc<AtomicBool>) {
    thread::spawn(move || {
        let client = TorBoxClient::net(Some(&key));
        let user = match client.me() {
            Ok(user) => user,
            Err(error) => {
                if cancel.load(Ordering::Relaxed) {
                    return;
                }
                let rejected = matches!(
                    error,
                    TorBoxError::Api {
                        status: 401 | 403,
                        ..
                    }
                );
                if rejected {
                    remove_key();
                }
                let mut model = lock(&shared);
                if cancel.load(Ordering::Relaxed) {
                    return;
                }
                model.status = Status::SignedOut;
                model.note = None;
                model.api_key = None;
                model.error = Some(if rejected {
                    "TorBox rejected the saved key. Sign in again.".into()
                } else {
                    format!("Could not check the saved TorBox key: {}", describe(&error))
                });
                model.bump();
                return;
            }
        };
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        let library_result = client.list_torrents();
        let mut model = lock(&shared);
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        model.user = Some(user);
        model.status = Status::SignedIn;
        model.note = None;
        model.error = None;
        apply_library(&mut model, library_result);
        model.bump();
    });
}

pub fn refresh_library(shared: &Shared) {
    let (key, cancel) = {
        let mut model = lock(shared);
        model.cancel.store(true, Ordering::Relaxed);
        let cancel = Arc::new(AtomicBool::new(false));
        model.cancel = cancel.clone();
        let Some(key) = model.api_key.clone() else {
            return;
        };
        model.note = Some("Refreshing TorBox library…".into());
        model.error = None;
        model.bump();
        (key, cancel)
    };
    let shared = shared.clone();
    thread::spawn(move || {
        let client = TorBoxClient::net(Some(&key));
        let result = client.list_torrents();
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        let mut model = lock(&shared);
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        model.note = None;
        apply_library(&mut model, result);
        model.bump();
    });
}

pub fn sign_out(shared: &Shared) {
    remove_key();
    let mut model = lock(shared);
    model.cancel.store(true, Ordering::Relaxed);
    model.cancel = Arc::new(AtomicBool::new(false));
    model.status = Status::SignedOut;
    model.api_key = None;
    model.user = None;
    model.library.clear();
    model.note = None;
    model.error = None;
    model.bump();
}

pub fn cancel(shared: &Shared) {
    let mut model = lock(shared);
    model.cancel.store(true, Ordering::Relaxed);
    model.cancel = Arc::new(AtomicBool::new(false));
    if !matches!(model.status, Status::SignedIn | Status::SignedOut) {
        model.status = Status::SignedOut;
        model.api_key = None;
        model.user = None;
        model.library.clear();
        model.note = None;
        model.error = None;
        model.bump();
    }
}

fn apply_library(model: &mut TorBoxModel, result: Result<Vec<TorrentInfo>, TorBoxError>) {
    match result {
        Ok(items) => {
            model.library = items;
            model.error = None;
        }
        Err(error) => {
            model.library.clear();
            model.error = Some(format!(
                "Could not load TorBox library: {}",
                describe(&error)
            ));
        }
    }
}

fn sleep_cancellable(total: Duration, cancel: &AtomicBool) -> bool {
    let until = Instant::now() + total;
    while Instant::now() < until {
        if cancel.load(Ordering::Relaxed) {
            return false;
        }
        let remaining = until.saturating_duration_since(Instant::now());
        thread::sleep(remaining.min(Duration::from_millis(200)));
    }
    !cancel.load(Ordering::Relaxed)
}

pub fn describe(error: &TorBoxError) -> String {
    match error {
        TorBoxError::Transport(nuvio_data::FetchError::TimedOut) => "TorBox timed out.".into(),
        TorBoxError::Transport(_) => "Could not reach TorBox.".into(),
        TorBoxError::Http { status, .. } => format!("TorBox returned HTTP {status}."),
        TorBoxError::Api {
            status,
            error,
            detail,
        } => {
            if let Some(detail) = detail {
                detail.clone()
            } else if let Some(code) = error {
                format!("TorBox error {code} (HTTP {status}).")
            } else {
                format!("TorBox error (HTTP {status}).")
            }
        }
        TorBoxError::MissingApiKey => "No TorBox API key is stored.".into(),
        TorBoxError::Parse(_) => "TorBox answered with an unexpected response.".into(),
    }
}

pub fn plan_name(plan: Option<i64>) -> &'static str {
    match plan {
        Some(0) => "Free",
        Some(1) => "Essential",
        Some(2) => "Pro",
        Some(3) => "Standard",
        _ => "TorBox",
    }
}

// ---------------------------------------------------------------------------------------------
// key persistence
// ---------------------------------------------------------------------------------------------

fn key_candidates() -> Vec<PathBuf> {
    if let Some(path) = std::env::var_os("NUVIO_TORBOX_KEY_FILE") {
        if !path.is_empty() {
            return vec![PathBuf::from(path)];
        }
    }
    let id = nuvio_base::paths::app_id();
    let mut paths = Vec::new();
    if cfg!(feature = "wayland") {
        paths.push(PathBuf::from(format!("/media/developer/{id}-torbox.key")));
        paths.push(PathBuf::from(format!("/media/internal/.{id}-torbox.key")));
    }
    paths.push(nuvio_base::paths::runtime_dir().join("torbox.key"));
    paths.push(nuvio_base::paths::in_app_dir("torbox.key"));
    paths
}

fn load_key() -> Option<String> {
    // An explicit API key for development / TV provisioning wins over saved device-auth keys.
    if let Some(key) = std::env::var_os("NUVIO_TORBOX_API_KEY") {
        let key = key.to_string_lossy();
        let key = key.trim();
        if !key.is_empty() {
            return Some(key.to_owned());
        }
    }
    for path in key_candidates() {
        if let Ok(text) = fs::read_to_string(&path) {
            let text = text.trim();
            if !text.is_empty() {
                return Some(text.to_owned());
            }
        }
    }
    None
}

fn save_key(key: &str) -> bool {
    use std::io::Write;
    for path in key_candidates() {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                let _ = fs::create_dir_all(parent);
            }
        }
        let mut options = fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        if let Ok(mut file) = options.open(&path) {
            if file.write_all(key.as_bytes()).is_ok() && file.write_all(b"\n").is_ok() {
                return true;
            }
        }
    }
    false
}

fn remove_key() {
    for path in key_candidates() {
        let _ = fs::remove_file(path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plan_names_match_the_api_docs() {
        assert_eq!(plan_name(Some(0)), "Free");
        assert_eq!(plan_name(Some(1)), "Essential");
        assert_eq!(plan_name(Some(2)), "Pro");
        assert_eq!(plan_name(Some(3)), "Standard");
        assert_eq!(plan_name(None), "TorBox");
    }

    #[test]
    fn error_descriptions_never_include_a_url_or_key() {
        let described = describe(&TorBoxError::Api {
            status: 409,
            error: Some("NOT_CACHED".into()),
            detail: Some("Torrent is not cached".into()),
        });
        assert_eq!(described, "Torrent is not cached");
        assert!(
            !describe(&TorBoxError::Transport(nuvio_data::FetchError::Transport)).contains("http")
        );
    }
}
