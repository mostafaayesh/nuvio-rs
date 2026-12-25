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
use webos_wayland::{
    Connection, GlContext, KeyState, PointerAxis, PointerButtonState, PointerEvent, RemoteKey,
    TextEvent, TextInput, WindowEvent, WindowOptions,
};

/// The app id when `APPID` is not set: the install directory's id (`xtask`'s APP_ID).
const DEFAULT_APP_ID: &str = "space.nuviors.webos";
/// The surface size when the compositor advertises no current output mode.
const FALLBACK_SIZE: (i32, i32) = (1920, 1080);
/// The idle loop's pause between reads when nothing is on screen to pace: only a short nap so a
/// remote press is picked up immediately; rendered frames are paced by the compositor swap.
const IDLE_POLL: Duration = Duration::from_millis(2);
const REPEAT_DELAY: Duration = Duration::from_millis(420);
const REPEAT_EVERY: Duration = Duration::from_millis(90);

/// A held direction key repeats like a television remote: one press, then repeats while held.
#[derive(Default)]
struct RemoteRepeat {
    held: Option<HeldDirection>,
}

struct HeldDirection {
    key: RemoteKey,
    raw: u32,
    next_repeat: Instant,
}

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
    // webOS on-screen keyboard: a text_model bound to the window. It only shows while the Search
    // page is open and activated; commits/preedit/keysyms arrive via `take_text_events`.
    let text_input: Option<TextInput> = match connection.create_text_input(&window) {
        Ok(input) => Some(input),
        Err(err) => {
            eprintln!("nuvio: on-screen keyboard unavailable: {err}");
            None
        }
    };
    crate::torbox_ui::set_osk_available(text_input.is_some());
    let mut osk_active = false;
    let mut osk_panel_shown = false;

    let start = Instant::now();
    let probe = std::env::var_os("NUVIO_PROBE").is_some();
    let mut last_ms = 0u32;
    let mut last_rev = 0u32;
    let mut keys = RemoteRepeat::default();
    let mut system_cursor_hidden = false;
    let mut pointer_standby_requested = false;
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

        // Magic Remote pointer: the app draws its own cursor, so hide the system one once a
        // pointer is advertised. Motion shows our cursor, D-pad keys hide it (below).
        if connection.has_pointer() && !system_cursor_hidden {
            if let Err(err) = connection.set_cursor_visibility(false) {
                eprintln!("nuvio: hide system cursor: {err}");
            }
            system_cursor_hidden = true;
        }
        if connection.has_pointer() {
            if !pointer_standby_requested {
                if let Err(err) = connection.request_mrcu_standby_timer() {
                    eprintln!("nuvio: magic remote timer: {err}");
                }
                let _ = connection.set_mrcu_standby_timer(3000);
                pointer_standby_requested = true;
            }
            for event in connection.take_pointer_events() {
                match event {
                    PointerEvent::Enter {
                        surface_x,
                        surface_y,
                    }
                    | PointerEvent::Motion {
                        x: surface_x,
                        y: surface_y,
                        ..
                    } => {
                        crate::pointer::move_cursor(surface_x as f32, surface_y as f32);
                    }
                    PointerEvent::Leave => crate::pointer::leave(),
                    PointerEvent::Button {
                        button: 272,
                        state: PointerButtonState::Pressed,
                        ..
                    } => {
                        let c = crate::pointer::cursor();
                        crate::pointer::click(c.x, c.y);
                    }
                    PointerEvent::Axis {
                        axis: PointerAxis::VerticalScroll,
                        value,
                        ..
                    } => {
                        let c = crate::pointer::cursor();
                        crate::pointer::scroll(c.x, c.y, value as f32);
                    }
                    _ => {}
                }
            }
        }

        let search_open = {
            let model = shared
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            model.page == crate::torbox_ui::Page::Search
        };
        if search_open != osk_active {
            if let Some(input) = text_input.as_ref() {
                if search_open {
                    let query = {
                        let model = shared
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner());
                        model.search_query.clone()
                    };
                    if let Err(err) = input.activate() {
                        eprintln!("nuvio: OSK activate: {err}");
                    }
                    let cursor = query.len() as u32;
                    if let Err(err) = input.set_surrounding_text(&query, cursor, cursor) {
                        eprintln!("nuvio: OSK surrounding text: {err}");
                    }
                    if let Err(err) = input.show() {
                        eprintln!("nuvio: OSK show: {err}");
                    }
                    osk_panel_shown = true;
                    crate::torbox_ui::set_osk_panel_shown(&shared, true);
                } else {
                    let _ = input.hide();
                    let _ = input.deactivate();
                    osk_panel_shown = false;
                    crate::torbox_ui::set_osk_panel_shown(&shared, false);
                }
            }
            osk_active = search_open;
        }
        let mut sync_surrounding = false;
        for event in connection.take_text_events() {
            match event {
                TextEvent::Commit(text) => crate::torbox_ui::osk_type_text(&shared, &text),
                TextEvent::Preedit(text) => {
                    crate::torbox_ui::set_search_preedit(&shared, text);
                }
                TextEvent::InputPanel(state) => {
                    let shown = state == webos_wayland::InputPanelState::Shown;
                    if osk_panel_shown != shown {
                        osk_panel_shown = shown;
                        crate::torbox_ui::set_osk_panel_shown(&shared, shown);
                        // Closing the compositor keyboard hands key focus back to the app.
                        if !shown {
                            if let Some(input) = text_input.as_ref() {
                                let _ = input.deactivate();
                            }
                        }
                    }
                }
                TextEvent::KeySym {
                    sym,
                    state: KeyState::Pressed,
                    time_ms,
                } => match sym {
                    0xff08 => {
                        crate::torbox_ui::backspace_text(&shared);
                        sync_surrounding = true;
                    }
                    0xff0d => crate::torbox_ui::submit_search(&shared),
                    _ => eprintln!("nuvio: OSK keysym {sym:#x} at {time_ms}"),
                },
                TextEvent::KeySym { .. } => {}
                _ => {}
            }
        }
        if sync_surrounding {
            if let Some(input) = text_input.as_ref() {
                let (query, preedit) = {
                    let model = shared
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                    (model.search_query.clone(), model.search_preedit.clone())
                };
                let cursor = query.len() as u32;
                let _ = input.set_surrounding_text(&format!("{query}{preedit}"), cursor, cursor);
            }
        }
        let (tick, ms) = frame_tick(start, last_ms);
        last_ms = ms;
        crate::sync_model(&mut d, &shared, &mut last_rev);
        if let Some(request) = crate::torbox_ui::take_playback(&shared) {
            let (url, info) = request.into_parts();
            let outcome =
                crate::s2::play_in_window(&mut connection, &window, &gl, &app_id, url, info);
            match &outcome {
                Ok(progress) => crate::torbox_ui::playback_finished(&shared, None, Some(*progress)),
                Err(err) => crate::torbox_ui::playback_finished(&shared, Some(err.clone()), None),
            }
            continue;
        }
        let mut inputs = keys.collect(&mut connection, ms);
        if inputs.iter().any(|event| {
            matches!(
                event.kind,
                InputKind::Key {
                    edge: Edge::Down | Edge::Repeat,
                    ..
                }
            )
        }) {
            crate::pointer::hide_cursor();
        }
        // While the keyboard panel is up Back closes it (the compositor may or may not consume
        // it first); it must never leak into the screen and leave Search. OK is never hijacked:
        // with the keyboard closed OK operates on the search results like any other button.
        if search_open && text_input.is_some() && osk_panel_shown {
            let back_pressed = inputs.iter().any(|event| {
                matches!(
                    event.kind,
                    InputKind::Key {
                        key: Key::Back,
                        edge: Edge::Down,
                        ..
                    }
                )
            });
            if back_pressed {
                if let Some(input) = text_input.as_ref() {
                    let _ = input.hide();
                }
                osk_panel_shown = false;
                crate::torbox_ui::set_osk_panel_shown(&shared, false);
                inputs.retain(|event| {
                    !matches!(
                        event.kind,
                        InputKind::Key {
                            key: Key::Back,
                            edge: Edge::Down,
                            ..
                        }
                    )
                });
            }
        }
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
        std::thread::sleep(IDLE_POLL);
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

fn remote_event(key: RemoteKey, raw: u32, ms: u32, edge: Edge) -> InputEvent<u32> {
    InputEvent {
        at: Tick {
            ms,
            dt_us: if edge == Edge::Repeat { 90_000 } else { 16_667 },
        },
        source: Source::Sdl,
        kind: InputKind::Key {
            key: machine_key(key),
            sym: raw,
            wcode: raw,
            edge,
            at_edge: false,
        },
    }
}

impl RemoteRepeat {
    /// The remote's presses and releases as machine inputs. Presses are edges; directions repeat
    /// while held (the Wayland keyboard sends no repeat of its own); releases clear the hold.
    fn collect(&mut self, connection: &mut Connection, ms: u32) -> Vec<InputEvent<u32>> {
        let mut out = Vec::new();
        for event in connection.take_key_events() {
            match event.state {
                KeyState::Pressed => {
                    out.push(remote_event(event.key, event.raw, ms, Edge::Down));
                    if matches!(
                        event.key,
                        RemoteKey::Up | RemoteKey::Down | RemoteKey::Left | RemoteKey::Right
                    ) {
                        self.held = Some(HeldDirection {
                            key: event.key,
                            raw: event.raw,
                            next_repeat: Instant::now() + REPEAT_DELAY,
                        });
                    }
                }
                KeyState::Released => {
                    if self.held.as_ref().is_some_and(|h| h.key == event.key) {
                        self.held = None;
                    }
                    out.push(remote_event(event.key, event.raw, ms, Edge::Up));
                }
            }
        }
        if let Some(held) = self.held.as_mut() {
            let now = Instant::now();
            if now >= held.next_repeat {
                held.next_repeat = now + REPEAT_EVERY;
                out.push(remote_event(held.key, held.raw, ms, Edge::Repeat));
            }
        }
        out
    }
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
