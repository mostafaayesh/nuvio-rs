//! The television's loop: webos_wayland owns the Wayland connection, the fullscreen webOS shell
//! window and the EGL/GLES2 context. The renderer and the interface are the ones the simulator
//! runs; only the window, the context and the event loop change.
//!
//! Remote keys are the seam: webos_wayland does not deliver them yet (its wl_seat key input is the
//! next change in that crate), so [`remote_inputs`] is empty and the television draws the
//! interface without driving it.

use crate::screen::frame_tick;
use crate::{boot, init_renderer, paint, probe_pixels};
use nuvio_machine::machine::InputEvent;
use std::time::{Duration, Instant};
use webos_wayland::{Connection, GlContext, WindowEvent, WindowOptions};

/// The app id when `APPID` is not set: the install directory's id (`xtask`'s APP_ID).
const DEFAULT_APP_ID: &str = "space.nuviors.webos";
/// The surface size when the compositor advertises no current output mode.
const FALLBACK_SIZE: (i32, i32) = (1920, 1080);
/// The idle loop's pace: one turn per 16 ms, the same as the simulator's delay.
const FRAME: Duration = Duration::from_millis(16);

pub fn run() -> ! {
    let app_id = std::env::var("APPID")
        .ok()
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| DEFAULT_APP_ID.to_string());
    let mut connection =
        Connection::connect().unwrap_or_else(|err| fatal(format!("connect: {err}")));
    let window = connection
        .create_window(WindowOptions::new(app_id).title("Nuvio").fullscreen(true))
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

    init_renderer();
    let (mut d, mut rig) = boot();

    let start = Instant::now();
    let probe = std::env::var_os("NUVIO_PROBE").is_some();
    let mut last_ms = 0u32;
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
        if paint(&mut d, &mut rig, tick, remote_inputs()) {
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

/// The remote-key seam. The keys the television's remote sends, as machine inputs: fill this from
/// webos_wayland's key events once that API lands, mapping them as the simulator's
/// `machine_key` does in `sdl.rs`. Until then no key ever reaches the interface.
fn remote_inputs() -> Vec<InputEvent<u32>> {
    Vec::new()
}

fn fatal(message: String) -> ! {
    eprintln!("nuvio: {message}");
    nuvio_base::process::exit_now(1)
}
