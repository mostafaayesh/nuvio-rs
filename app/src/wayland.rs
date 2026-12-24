//! The television's loop: webos_wayland owns the Wayland connection, the fullscreen webOS shell
//! window and the EGL/GLES2 context. The renderer and the interface are the ones the simulator
//! runs; only the window, the context and the event loop change.
//!
//! Remote keys arrive as `wl_seat` keyboard events and map onto the machine's key vocabulary
//! ([`remote_inputs`]) exactly as the simulator's `machine_key` does.

use crate::screen::frame_tick;
use crate::{boot, init_renderer, paint, probe_pixels};
use nuvio_machine::machine::{Edge, InputEvent, InputKind, Key, Source, Tick};
use std::time::{Duration, Instant};
use webos_wayland::{Connection, GlContext, KeyState, RemoteKey, WindowEvent, WindowOptions};

/// The app id when `APPID` is not set: the install directory's id (`xtask`'s APP_ID).
const DEFAULT_APP_ID: &str = "space.nuviors.webos";
/// The surface size when the compositor advertises no current output mode.
const FALLBACK_SIZE: (i32, i32) = (1920, 1080);
/// The idle loop's pace: one turn per 16 ms, the same as the simulator's delay.
const FRAME: Duration = Duration::from_millis(16);

pub fn run() -> ! {
    prepare_env();
    let app_id = std::env::var("APPID")
        .ok()
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| DEFAULT_APP_ID.to_string());
    let mut connection =
        Connection::connect().unwrap_or_else(|err| fatal(format!("connect: {err}")));
    let window = connection
        .create_window(
            WindowOptions::new(&app_id)
                .title("Nuvio")
                .fullscreen(true)
                // Claim Back: without it the compositor consumes Back for itself. With it the remote
                // delivers evdev 412 (aliased to RemoteKey::Back by webos-wayland).
                .property("_WEBOS_ACCESS_POLICY_KEYS_BACK", "true"),
        )
        .unwrap_or_else(|err| fatal(format!("create window: {err}")));
    connection
        .roundtrip()
        .unwrap_or_else(|err| fatal(format!("roundtrip: {err}")));
    let (width, height) = connection
        .outputs()
        .iter()
        .find_map(|output| output.current_mode())
        .map(|mode| (mode.width, mode.height))
        .unwrap_or(FALLBACK_SIZE);

    let gl = GlContext::new(&connection, &window, width, height)
        .unwrap_or_else(|err| fatal(format!("EGL/GLES: {err}")));
    gl.set_swap_interval(1)
        .unwrap_or_else(|err| fatal(format!("swap interval: {err}")));

    // S2 playback gate: `NUVIO_S2=<url>` runs the URI probe against the exported window instead of
    // the interface. The URL is consumed only by the probe driver and never logged.
    if let Ok(url) = std::env::var("NUVIO_S2") {
        let url = url.trim().to_owned();
        if !url.is_empty() {
            crate::s2::run(&mut connection, &window, &gl, &app_id, url);
        }
    }

    init_renderer();
    let (mut d, mut rig, shared) = boot();

    let start = Instant::now();
    let probe = std::env::var_os("NUVIO_PROBE").is_some();
    let mut last_ms = 0u32;
    let mut last_rev = 0u32;
    loop {
        let mut quit = false;
        while let Some(event) = connection
            .poll_event()
            .unwrap_or_else(|err| fatal(format!("poll events: {err}")))
        {
            match event {
                WindowEvent::Close => quit = true,
                WindowEvent::StateChanged(state) => eprintln!("window state: {state}"),
                WindowEvent::StateAboutToChange(state) => {
                    eprintln!("window state about to change: {state}")
                }
                WindowEvent::PositionChanged { x, y } => eprintln!("window position: {x},{y}"),
                WindowEvent::Exposed(rects) => eprintln!("exposed: {rects:?}"),
            }
        }
        if quit {
            break;
        }

        let (tick, ms) = frame_tick(start, last_ms);
        last_ms = ms;
        crate::sync_model(&mut d, &shared, &mut last_rev);
        if let Some(request) = crate::torbox_ui::take_playback(&shared) {
            let outcome = crate::s2::play_in_window(
                &mut connection,
                &window,
                &gl,
                &app_id,
                request.into_url(),
            );
            crate::torbox_ui::playback_finished(&shared, outcome.err());
            continue;
        }
        let inputs = remote_inputs(&mut connection, ms);
        if paint(&mut d, &mut rig, tick, inputs) {
            if probe {
                let (dw, dh) = gl
                    .surface_size()
                    .unwrap_or_else(|err| fatal(format!("surface size: {err}")));
                probe_pixels(dw, dh);
            }
            // The frame callback fires once this frame is on screen; while the interface draws,
            // the loop keeps asking for them and swapping.
            connection
                .request_frame(&window)
                .unwrap_or_else(|err| fatal(format!("request frame: {err}")));
            gl.swap_buffers()
                .unwrap_or_else(|err| fatal(format!("swap: {err}")));
        }
        std::thread::sleep(FRAME);
    }

    drop(gl);
    drop(window);
    drop(connection);
    nuvio_base::process::exit_now(0);
}

/// The television's Wayland environment when the launcher leaves it incomplete: the compositor
/// listens on `/tmp/xdg/wayland-0`, which libwayland only finds through `XDG_RUNTIME_DIR` and
/// `WAYLAND_DISPLAY` (a launcher that does not export them leaves the app with
/// `Could not find wayland compositor`). Existing values win.
fn prepare_env() {
    let runtime_ok = std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|value| !value.is_empty())
        .is_some_and(|value| std::path::Path::new(&value).is_dir());
    if !runtime_ok && std::path::Path::new("/tmp/xdg").is_dir() {
        std::env::set_var("XDG_RUNTIME_DIR", "/tmp/xdg");
    }
    if std::env::var_os("WAYLAND_DISPLAY").is_none_or(|value| value.is_empty()) {
        std::env::set_var("WAYLAND_DISPLAY", "wayland-0");
    }
}

/// The remote-key seam: the remote's presses, as machine inputs. Only presses become input edges
/// (the keyboard sends no hardware repeat; a held direction relies on the machine's own repeat
/// handling); releases are spent. Releases and unknown vendor codes never reach the interface.
fn remote_inputs(connection: &mut Connection, ms: u32) -> Vec<InputEvent<u32>> {
    connection
        .take_key_events()
        .into_iter()
        .filter(|event| event.state == KeyState::Pressed)
        .map(|event| InputEvent {
            at: Tick { ms, dt_us: 16_667 },
            source: Source::Sdl,
            kind: InputKind::Key {
                key: machine_key(event.key),
                sym: event.raw,
                wcode: event.raw,
                edge: Edge::Down,
                at_edge: false,
            },
        })
        .collect()
}

/// The remote key's machine meaning: the directions, OK and Back; every other button is `Other`.
fn machine_key(key: RemoteKey) -> Key {
    match key {
        RemoteKey::Up => Key::Up,
        RemoteKey::Down => Key::Down,
        RemoteKey::Left => Key::Left,
        RemoteKey::Right => Key::Right,
        RemoteKey::Ok => Key::Ok,
        RemoteKey::Back => Key::Back,
        _ => Key::Other,
    }
}

pub(crate) fn fatal(message: String) -> ! {
    eprintln!("nuvio: {message}");
    nuvio_base::process::exit_now(1)
}
