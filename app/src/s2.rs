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
use std::sync::Mutex;
use std::time::{Duration, Instant};
use webos_wayland::{
    Connection, ExportedType, ExportedWindow, GlContext, Rect, Window, WindowEvent,
};

static SINK: StarfishSink = StarfishSink;
static PLANE: PlaneOwner = PlaneOwner::new();
static AUTHORIZED_URL: Mutex<Option<String>> = Mutex::new(None);
/// The live `ExportedWindow` the installed plane callbacks reach. Main thread only; cleared before
/// the window is dropped.
static EXPORTED: AtomicPtr<ExportedWindow> = AtomicPtr::new(std::ptr::null_mut());

const EXPORT_WAIT: Duration = Duration::from_secs(5);
const SESSION_LIMIT: Duration = Duration::from_secs(90);
const PRODUCT_SESSION_LIMIT: Duration = Duration::from_secs(4 * 3600);
const RELEASE_GRACE: Duration = Duration::from_secs(150);
const FRAME: Duration = Duration::from_millis(10);

struct UrlGuard;
impl UrlGuard {
    fn arm(url: &str) -> Self {
        let mut guard = AUTHORIZED_URL
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *guard = Some(url.to_owned());
        Self
    }
}
impl Drop for UrlGuard {
    fn drop(&mut self) {
        let mut guard = AUTHORIZED_URL
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *guard = None;
    }
}

struct ExportedGuard;
impl Drop for ExportedGuard {
    fn drop(&mut self) {
        EXPORTED.store(std::ptr::null_mut(), Ordering::Release);
    }
}

fn authorize_url(candidate: &str) -> bool {
    AUTHORIZED_URL
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .as_deref()
        == Some(candidate)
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
    let variant = match variant_of(std::env::var("NUVIO_S2_VARIANT").ok()) {
        Ok(variant) => variant,
        Err(err) => crate::wayland::fatal(format!("s2: {err}")),
    };
    if let Err(err) = play_session(
        connection,
        window,
        gl,
        app_id,
        url,
        crate::torbox_ui::NowPlaying {
            title: "Stream probe".into(),
            ..crate::torbox_ui::NowPlaying::default()
        },
        "s2",
        variant,
        SESSION_LIMIT,
        None,
    ) {
        crate::wayland::fatal(format!("s2: {err}"));
    }
    nuvio_base::process::exit_now(0);
}

/// Product playback for a selected TorBox stream: exports the app window, plays the URL through
/// the URI media service on the hardware plane, and returns once the session is released (Back,
/// end of stream or failure). The URL is authorized only for this session and never logged.
pub fn play_in_window(
    connection: &mut Connection,
    window: &Window,
    gl: &GlContext,
    app_id: &str,
    url: String,
    info: crate::torbox_ui::NowPlaying,
    shared: &crate::torbox_ui::Shared,
) -> Result<crate::torbox_ui::PlayProgress, String> {
    play_session(
        connection,
        window,
        gl,
        app_id,
        url,
        info,
        "play",
        Variant::AtLoad,
        PRODUCT_SESSION_LIMIT,
        Some(shared),
    )
}

type PendingSegments = std::sync::Arc<Mutex<Option<Vec<crate::skip::Segment>>>>;

fn spawn_prompt_segments(info: &crate::torbox_ui::NowPlaying, pending: PendingSegments) {
    if !crate::prefs::skip_prompts() {
        return;
    }
    let Some(imdb_id) = info.content_id.clone() else {
        return;
    };
    let season = info.season;
    let episode = info.episode;
    let is_movie = info.is_movie;
    std::thread::spawn(move || {
        let mapped = nuvio_data::fetch_introdb_segments(
            &crate::cache::CachedHttp,
            &imdb_id,
            season,
            episode,
            is_movie,
        )
        .map(|segments| {
            segments
                .into_iter()
                .map(|segment| crate::skip::Segment {
                    kind: match segment.kind {
                        nuvio_data::SkipSegmentKind::Intro => crate::skip::SegmentKind::Intro,
                        nuvio_data::SkipSegmentKind::Recap => crate::skip::SegmentKind::Recap,
                        nuvio_data::SkipSegmentKind::Credits => crate::skip::SegmentKind::Credits,
                    },
                    start_ms: segment.start_ms,
                    end_ms: segment.end_ms,
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
        *pending.lock().unwrap_or_else(|p| p.into_inner()) = Some(mapped);
    });
}

fn sync_prompt_context(
    overlay: &mut crate::controls::Overlay,
    pending: &PendingSegments,
    shared: Option<&crate::torbox_ui::Shared>,
    next: Option<&crate::skip::NextEpisode>,
    ctrl: &nuvio_play_uri::uriprobe_drive::ControlState,
) {
    if let Some(segments) = pending.lock().unwrap_or_else(|p| p.into_inner()).take() {
        overlay.set_segments(segments);
    }
    let (Some(shared), Some(next)) = (shared, next) else {
        return;
    };
    overlay.set_lookup(crate::torbox_ui::next_lookup_state(shared, &next.video_id));
    if overlay.next_lookup_due(ctrl) {
        crate::torbox_ui::prefetch_next_episode(shared, &next.video_id, "series");
    }
}

#[allow(clippy::too_many_arguments)]
#[expect(
    clippy::too_many_lines,
    reason = "legacy draw/handler function; split tracked in docs/QUALITY-BASELINE.md"
)]
fn play_session(
    connection: &mut Connection,
    window: &Window,
    gl: &GlContext,
    app_id: &str,
    url: String,
    info: crate::torbox_ui::NowPlaying,
    prefix: &'static str,
    variant: Variant,
    session_limit: Duration,
    shared: Option<&crate::torbox_ui::Shared>,
) -> Result<crate::torbox_ui::PlayProgress, String> {
    let known_duration = info.duration_ms;
    let next_episode = info.next_episode.clone();
    let pending_segments = std::sync::Arc::new(Mutex::new(None));
    spawn_prompt_segments(&info, pending_segments.clone());
    let now_playing = info;
    let resume_ms = now_playing.start_position_ms;
    let kind = kind_of(&url);
    eventlog::log(&format!(
        "{prefix}: start variant={variant:?} kind={kind:?} url_len={}",
        url.len()
    ));

    // Commit one transparent frame so the surface has a buffer before it is exported. The Starfish
    // video plane composites BELOW the app surface (the SDL shell cleared the surface's opaque
    // region for exactly this reason): an opaque black buffer here covers the picture (R4). The
    // EGL config carries an 8-bit alpha channel, so clearing alpha 0 punches the hole.
    unsafe {
        // Keep the surface opaque black while the Starting screen is up; clear transparent only
        // once playback begins so the video plane shows through.
        crate::raw::glClearColor(0.0, 0.0, 0.0, 1.0);
        crate::raw::glClear(0x4000);
    }
    gl.swap_buffers().map_err(|err| format!("swap: {err}"))?;
    let exported = connection
        .export_window(window, ExportedType::VideoObject)
        .map_err(|err| format!("export window: {err}"))?;
    let deadline = Instant::now() + EXPORT_WAIT;
    let mut window_id = None;
    while Instant::now() < deadline {
        while let Some(event) = connection
            .poll_event()
            .map_err(|err| format!("poll events: {err}"))?
        {
            if let WindowEvent::Close = event {
                return Err("window closed before export".into());
            }
        }
        if let Some(id) = exported.window_id() {
            window_id = Some(id);
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let Some(window_id) = window_id else {
        eventlog::log(&format!(
            "{prefix}: window id=none (no window_id_assigned within 5s)"
        ));
        return Err("window id=none".into());
    };
    eventlog::log(&format!("{prefix}: window id={window_id}"));

    let _url_guard = UrlGuard::arm(&url);
    EXPORTED.store(
        &exported as *const ExportedWindow as *mut ExportedWindow,
        Ordering::Release,
    );
    let export_guard = ExportedGuard;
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
    let mut resume_pending = resume_ms;
    let mut session = UriSession::open(config, &mt);

    let started = Instant::now();
    let mut stop_sent = false;
    let mut stop_sent_at: Option<Instant> = None;
    let mut overlay = crate::controls::Overlay::new(now_playing);
    let clear_transparent = || unsafe {
        crate::raw::glClearColor(0.0, 0.0, 0.0, 0.0);
        crate::raw::glClear(0x4000);
    };
    let clear_opaque_black = || unsafe {
        crate::raw::glClearColor(0.0, 0.0, 0.0, 1.0);
        crate::raw::glClear(0x4000);
    };
    let mut settle = |_attempt: (), how: Settle| {
        eventlog::log(&format!("{prefix}: settle {how:?}"));
        true
    };
    while !session.ready_to_release() {
        let mut close_requested = false;
        while let Some(event) = connection
            .poll_event()
            .map_err(|err| format!("poll events: {err}"))?
        {
            if let WindowEvent::Close = event {
                close_requested = true;
                eventlog::log(&format!("{prefix}: window close requested"));
            }
        }
        let now = Instant::now();
        let mut back = false;
        for key_event in connection.take_key_events() {
            if overlay.on_key(
                key_event.key.into(),
                key_event.state.into(),
                &mut session,
                now,
            ) {
                back = true;
            }
        }
        let elapsed = started.elapsed();
        if !stop_sent && (back || close_requested || elapsed >= session_limit) {
            eventlog::log(
                if back {
                    format!("{prefix}: stop requested (Back)")
                } else if close_requested {
                    format!("{prefix}: stop requested (window close)")
                } else {
                    format!(
                        "{prefix}: stop requested ({}s limit)",
                        session_limit.as_secs()
                    )
                }
                .as_str(),
            );
            overlay.hide();
            session.stop(&mut settle, &mt);
            stop_sent = true;
            stop_sent_at = Some(Instant::now());
        }
        // The release grace runs from when stop was sent, not from the start of playback.
        if let Some(sent) = stop_sent_at {
            if sent.elapsed() >= RELEASE_GRACE {
                eventlog::log(&format!("{prefix}: release not acknowledged within 150s"));
                drop(export_guard);
                drop(exported);
                return Err("timed out waiting for release".into());
            }
        }
        let poll = session.poll();
        let now_ms = session.now_ms();
        session.advance(&mut settle, &mt, poll, now_ms);
        // Controls are drawn on the app surface above the hardware video plane (transparent
        // elsewhere); hidden overlay costs nothing but one transparent clear frame. Every overlay
        // frame goes through the straight-alpha pass first so translucent glass is not darkened
        // twice by the compositor.
        if let Some(position) = resume_pending {
            if session.control_state().ready {
                resume_pending = None;
                if session.request_seek(position).is_ok() {
                    eventlog::log(&format!("{prefix}: resume seek {position}ms"));
                }
            }
        }
        let ctrl = session.control_state();
        overlay.auto_subtitle(&ctrl, &mut session);
        sync_prompt_context(
            &mut overlay,
            &pending_segments,
            shared,
            next_episode.as_ref(),
            &ctrl,
        );
        match overlay.tick(now, &ctrl, &mut session) {
            crate::controls::Frame::Draw if !stop_sent => {
                let starting = overlay.starting_phase();
                nuvio_gfx::gfx::straighten::frame_begin();
                if starting {
                    clear_opaque_black();
                } else {
                    clear_transparent();
                }
                let view = overlay.view(&ctrl);
                let hdr = view.hdr;
                let painter = nuvio_ui::Painter::root();
                if hdr {
                    nuvio_ui::output_gain(0.75, || {
                        crate::lamplight::draw_controls(painter, &view);
                    });
                } else {
                    crate::lamplight::draw_controls(painter, &view);
                }
                if !starting {
                    nuvio_gfx::gfx::straighten::straighten_surface(true);
                }
                gl.swap_buffers().map_err(|err| format!("swap: {err}"))?;
                overlay.drawn(&ctrl);
            }
            crate::controls::Frame::Draw | crate::controls::Frame::ClearOnce => {
                nuvio_gfx::gfx::straighten::frame_begin();
                if overlay.starting_phase() && !stop_sent {
                    clear_opaque_black();
                } else {
                    clear_transparent();
                }
                gl.swap_buffers().map_err(|err| format!("swap: {err}"))?;
                overlay.drawn(&ctrl);
            }
            crate::controls::Frame::Idle => {}
        }
        std::thread::sleep(if overlay.animating() {
            Duration::from_millis(4)
        } else {
            FRAME
        });
    }
    let final_state = session.control_state();
    let end = overlay.end_state(session.ended());
    let mut end_position = final_state.reported_position_ms.or(final_state.position_ms);
    let end_duration = final_state.duration_ms.or(known_duration);
    if matches!(
        end,
        crate::torbox_ui::PlayEnd::Ended | crate::torbox_ui::PlayEnd::Next { .. }
    ) {
        if let Some(duration) = end_duration {
            end_position = Some(duration);
        }
    }
    let progress = crate::torbox_ui::PlayProgress {
        position_ms: end_position,
        duration_ms: end_duration,
        end,
        touched: overlay.touched(),
    };
    session.release(&mt);
    drop(export_guard);
    drop(exported);
    eventlog::log(&format!(
        "{prefix}: done elapsed_ms={} log={}",
        started.elapsed().as_millis(),
        eventlog::events_log().display()
    ));
    Ok(progress)
}
