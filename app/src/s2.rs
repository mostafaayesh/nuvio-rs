//! S2 playback gate harness: `NUVIO_S2=<url>` runs the URI probe against an exported window.
//!
//! The path under test is the webOS 5+ exported-window handoff (`docs/S2-PLAYBACK.md`):
//!
//! 1. the app creates the fullscreen shell window, commits one GL frame, exports it with
//!    `wl_webos_foreign` and waits for the compositor-assigned window id;
//! 2. the id and the place/destroy callbacks are installed into `video_plane` before anything
//!    reads `vp_mode` (the mode is cached);
//! 3. the vendored URI probe driver (`nuvio_play_uri::uriprobe_drive`) registers on
//!    `com.webos.media`, loads the URL with `option.windowId`, plays it, and logs what the
//!    service answers (`uriprobe:` / summary tokens in the event log).
//!
//! The URL stays inside the driver; this module never logs it. `NUVIO_S2_VARIANT` selects
//! `atload` (default), `drive`, `late` or `none`.

use nuvio_base::eventlog;
use nuvio_base::task::MainThread;
use nuvio_os::tv::device;
use nuvio_os::tv::plane::PlaneOwner;
use nuvio_platform_webos::webos::video_plane;
use nuvio_platform_webos::webos::video_sink::StarfishSink;
use nuvio_platform_webos::webos::URI_MEDIA;
use nuvio_play_uri::uriprobe::{AbrBps, Firmware, Kind, Settle, Variant};
use nuvio_play_uri::uriprobe_drive::{DriverConfig, UriSession};
use std::ffi::c_int;
use std::sync::atomic::{AtomicPtr, Ordering};
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use webos_wayland::{
    Connection, ExportedType, ExportedWindow, GlContext, Rect, Window, WindowEvent,
};

static SINK: StarfishSink = StarfishSink;
static PLANE: PlaneOwner = PlaneOwner::new();
static URL: OnceLock<String> = OnceLock::new();
/// The live `ExportedWindow` the installed plane callbacks reach. Main thread only; cleared before
/// the window is dropped.
static EXPORTED: AtomicPtr<ExportedWindow> = AtomicPtr::new(std::ptr::null_mut());

const EXPORT_WAIT: Duration = Duration::from_secs(5);
const SESSION_LIMIT: Duration = Duration::from_secs(90);
const RELEASE_GRACE: Duration = Duration::from_secs(150);
const FRAME: Duration = Duration::from_millis(10);

fn authorize_url(candidate: &str) -> bool {
    URL.get().is_some_and(|url| url == candidate)
}

unsafe extern "C" fn place_exported(
    src_w: c_int,
    src_h: c_int,
    dst_x: c_int,
    dst_y: c_int,
    dst_w: c_int,
    dst_h: c_int,
) -> c_int {
    let ptr = EXPORTED.load(Ordering::Acquire);
    if ptr.is_null() {
        return 0;
    }
    // SAFETY: the pointer is the live exported window owned by `run`, and every plane verb runs
    // on the same main thread.
    let exported = unsafe { &*ptr };
    let source = Rect {
        x: 0,
        y: 0,
        width: src_w,
        height: src_h,
    };
    let destination = Rect {
        x: dst_x,
        y: dst_y,
        width: dst_w,
        height: dst_h,
    };
    match exported.set_exported_window(source, destination) {
        Ok(()) => 0,
        Err(err) => {
            eventlog::log(&format!("s2: set_exported_window err({err})"));
            1
        }
    }
}

unsafe extern "C" fn destroy_exported() {
    // The Wayland object is destroyed by `ExportedWindow::drop` once the session releases.
    eventlog::log("s2: destroy exported window");
}

fn kind_of(url: &str) -> Kind {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    if path.to_ascii_lowercase().ends_with(".m3u8") {
        Kind::Hls
    } else {
        Kind::Direct
    }
}

fn variant_of(text: Option<String>) -> Result<Variant, String> {
    match text.as_deref().map(str::trim) {
        None | Some("") | Some("atload") => Ok(Variant::AtLoad),
        Some("drive") => Ok(Variant::Drive),
        Some("late") => Ok(Variant::Late),
        Some("none") => Ok(Variant::NoWindow),
        Some(other) => Err(format!("unknown NUVIO_S2_VARIANT={other}")),
    }
}

/// Runs the S2 probe in place of the interface, once `NUVIO_S2` is set. Never returns.
pub fn run(
    connection: &mut Connection,
    window: &Window,
    gl: &GlContext,
    app_id: &str,
    url: String,
) -> ! {
    let _ = URL.set(url.clone());
    let variant = match variant_of(std::env::var("NUVIO_S2_VARIANT").ok()) {
        Ok(variant) => variant,
        Err(err) => crate::wayland::fatal(format!("s2: {err}")),
    };
    let kind = kind_of(&url);
    eventlog::log(&format!(
        "s2: start variant={variant:?} kind={kind:?} url_len={}",
        url.len()
    ));

    // Commit one transparent frame so the surface has a buffer before it is exported. The Starfish
    // video plane composites BELOW the app surface (the SDL shell cleared the surface's opaque
    // region for exactly this reason): an opaque black buffer here covers the picture (R4). The
    // EGL config carries an 8-bit alpha channel, so clearing alpha 0 punches the hole.
    unsafe {
        crate::raw::glClearColor(0.0, 0.0, 0.0, 0.0);
        crate::raw::glClear(0x4000);
    }
    if let Err(err) = gl.swap_buffers() {
        crate::wayland::fatal(format!("s2: swap: {err}"));
    }
    let exported = match connection.export_window(window, ExportedType::VideoObject) {
        Ok(exported) => exported,
        Err(err) => crate::wayland::fatal(format!("s2: export window: {err}")),
    };
    let deadline = Instant::now() + EXPORT_WAIT;
    let mut window_id = None;
    while Instant::now() < deadline {
        while let Some(event) = connection
            .poll_event()
            .unwrap_or_else(|err| crate::wayland::fatal(format!("s2: poll events: {err}")))
        {
            if let WindowEvent::Close = event {
                crate::wayland::fatal("s2: window closed before export".to_owned());
            }
        }
        if let Some(id) = exported.window_id() {
            window_id = Some(id);
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let Some(window_id) = window_id else {
        eventlog::log("s2: window id=none (no window_id_assigned within 5s)");
        crate::wayland::fatal("s2: window id=none".to_owned());
    };
    eventlog::log(&format!("s2: window id={window_id}"));

    EXPORTED.store(
        &exported as *const ExportedWindow as *mut ExportedWindow,
        Ordering::Release,
    );
    unsafe {
        video_plane::install_exported_window(
            &window_id,
            Some(place_exported),
            Some(destroy_exported),
        );
    }

    let info = device::info();
    let firmware = Firmware {
        release: info.release.clone(),
        build: info.build.clone(),
    };
    let mt = unsafe { MainThread::assume() };
    let config = DriverConfig {
        attempt: (),
        variant,
        bps: AbrBps::default(),
        kind,
        url,
        app_id: app_id.to_owned(),
        authorize_url,
        firmware,
        transport: URI_MEDIA,
        sink: &SINK,
        log: eventlog::log,
        plane: &PLANE,
        release_allowance_ms: 10_000,
    };
    let mut session = UriSession::open(config, &mt);

    let started = Instant::now();
    let mut stop_sent = false;
    let mut settle = |_attempt: (), how: Settle| {
        eventlog::log(&format!("s2: settle {how:?}"));
        true
    };
    while !session.ready_to_release() {
        while let Some(event) = connection
            .poll_event()
            .unwrap_or_else(|err| crate::wayland::fatal(format!("s2: poll events: {err}")))
        {
            if let WindowEvent::Close = event {
                eventlog::log("s2: window close requested");
            }
        }
        let back = connection.take_key_events().into_iter().any(|event| {
            event.state == webos_wayland::KeyState::Pressed
                && event.key == webos_wayland::RemoteKey::Back
        });
        let elapsed = started.elapsed();
        if !stop_sent && (back || elapsed >= SESSION_LIMIT) {
            eventlog::log(if back {
                "s2: stop requested (Back)"
            } else {
                "s2: stop requested (90s limit)"
            });
            session.stop(&mut settle, &mt);
            stop_sent = true;
        }
        if elapsed >= RELEASE_GRACE {
            eventlog::log("s2: release not acknowledged within 150s");
            EXPORTED.store(std::ptr::null_mut(), Ordering::Release);
            drop(exported);
            crate::wayland::fatal("s2: timed out waiting for release".to_owned());
        }
        let poll = session.poll();
        let now_ms = session.now_ms();
        session.advance(&mut settle, &mt, poll, now_ms);
        std::thread::sleep(FRAME);
    }
    EXPORTED.store(std::ptr::null_mut(), Ordering::Release);
    session.release(&mt);
    drop(exported);
    eventlog::log(&format!(
        "s2: done elapsed_ms={} log={}",
        started.elapsed().as_millis(),
        eventlog::events_log().display()
    ));
    nuvio_base::process::exit_now(0);
}
