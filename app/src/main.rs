//! The Nuvio native app — v2: the first real interface.
//!
//! One Rust binary, no C boot shim (docs/BUILD.md's verdict). v1 proved the renderer; v2 runs
//! Nuvio's own screen — [`screen::NuvioScreen`], three focusable rows over the machine — through
//! the `nuvio_ui` dispatcher and the `nuvio_machine` engine, with the real Painter over the real
//! GL context. SDL keys translate into machine `InputEvent`s; the engine drives focus through the
//! screen's `Focusable`, activation lands in its `step`.
//!
//! Fonts resolve through `nuvio_base::paths::in_app_dir` — on a desktop that is
//! `$PLXNATIVE_APP_DIR` (point it at the repo's `pkg/`), on a television the install directory.

mod screen;
// The glibc 2.12 `getauxval` fallback for the television target (inert elsewhere).
mod compat;

use nuvio_base::task::MainThread;
use nuvio_machine::machine::{Edge, InputEvent, InputKind, Key, MachineId, NavOp, Source};
use nuvio_shell_sdl::{
    event::{self, Decoded},
    init::{self, GlProfile, InitHooks, InitSteps, SdlFlavor, SdlQuit},
    window::{OpenAsk, Placement, Window},
};
use nuvio_ui::dispatch::{Dispatcher, NoTap};
use screen::{frame_tick, NuvioArg, NuvioHost, NuvioRig};
use std::ffi::CString;
use std::os::raw::c_void;

/// The GL and SDL queries the loop and the probe draw with. GLES2 has the first two; the
/// drawable-size query serves the one-shot `NUVIO_PROBE` proof.
pub(crate) mod raw {
    use std::os::raw::{c_int, c_void};

    extern "C" {
        pub fn glClearColor(r: f32, g: f32, b: f32, a: f32);
        pub fn glClear(mask: u32);
        pub fn glReadPixels(
            x: c_int,
            y: c_int,
            w: c_int,
            h: c_int,
            format: u32,
            type_: u32,
            pixels: *mut c_void,
        );
        pub fn SDL_GL_GetDrawableSize(window: *mut c_void, w: *mut i32, h: *mut i32);
    }
}

const GL_COLOR_BUFFER_BIT: u32 = 0x4000;
const GL_RGBA: u32 = 0x1908;
const GL_UNSIGNED_BYTE: u32 = 0x1401;

/// SDL's sym codes for the keys the interface answers (the shell crate hands them over raw).
const SDLK_ESCAPE: u32 = 0x1B;
const SDLK_RETURN: u32 = 0x0D;
const SDLK_KP_ENTER: u32 = 0x4000_0058;
const SDLK_SPACE: u32 = 0x20;
const SDLK_UP: u32 = 0x4000_0052;
const SDLK_DOWN: u32 = 0x4000_0051;
const SDLK_LEFT: u32 = 0x4000_0050;
const SDLK_RIGHT: u32 = 0x4000_004F;
/// The packed key state's low byte: 1 is down (auto-repeat is bit 0x100).
const KEY_DOWN: u32 = 1;
const KEY_REPEAT: u32 = 0x100;

fn machine_key(sym: u32) -> Key {
    match sym {
        SDLK_UP => Key::Up,
        SDLK_DOWN => Key::Down,
        SDLK_LEFT => Key::Left,
        SDLK_RIGHT => Key::Right,
        SDLK_RETURN | SDLK_KP_ENTER | SDLK_SPACE => Key::Ok,
        SDLK_ESCAPE => Key::Back,
        _ => Key::Other,
    }
}

/// The one-shot `NUVIO_PROBE` proof: read the framebuffer after ten drawn frames and answer
/// numerically whether the interface painted — the centre pixel is the panel (not the clear
/// navy), and the frame holds bright ink (the rows and the heading).
fn probe_pixels(win: &Window) -> ! {
    let (mut dw, mut dh) = (0i32, 0i32);
    unsafe { raw::SDL_GL_GetDrawableSize(win.raw(), &mut dw, &mut dh) };
    let mut buf = vec![0u8; (dw as usize) * (dh as usize) * 4];
    unsafe {
        raw::glReadPixels(
            0,
            0,
            dw,
            dh,
            GL_RGBA,
            GL_UNSIGNED_BYTE,
            buf.as_mut_ptr() as *mut c_void,
        )
    };

    let at = |x: i32, y: i32| {
        let i = (x as usize + y as usize * dw as usize) * 4;
        (buf[i], buf[i + 1], buf[i + 2], buf[i + 3])
    };
    println!("probe centre: {:?}", at(dw / 2, dh / 2));
    let mut bright = 0usize;
    let mut max_lum = 0u8;
    for y in (0..dh).step_by(4) {
        for x in (0..dw).step_by(4) {
            let (r, g, b, _) = at(x, y);
            let lum = ((r as u32 + g as u32 + b as u32) / 3) as u8;
            if lum > max_lum {
                max_lum = lum;
            }
            if lum > 120 {
                bright += 1;
            }
        }
    }
    println!(
        "probe frame: bright_samples={bright} max_lum={max_lum} (a painted interface is thousands)"
    );
    nuvio_base::process::exit_now(0);
}

fn main() -> ! {
    // The main-thread proof every shell call takes. v2 IS the main thread; the app's own loop
    // proves it through the platform when the television entry lands.
    let mt = unsafe { MainThread::assume() };

    // The desktop's own SDL state: stock SDL2's event layout, a GLES2 context, no hooks around
    // `SDL_Init`, and the app owning `SDL_Quit`.
    let hooks = InitHooks {
        steps: InitSteps::NONE,
        flavor: SdlFlavor::Stock,
        gl: GlProfile::Es2,
        quit: SdlQuit::App,
    };
    unsafe { init::init(&mt, &hooks) }.expect("SDL init");
    init::request_gl(&mt, hooks.gl);

    // NUVIO_LOG=1: every engine log line to stderr (the eventlog tap — gfx/base log their
    // refusals through it, and a silent draw failure is unreadable without it).
    if std::env::var_os("NUVIO_LOG").is_some() {
        let _ = nuvio_base::eventlog::set_tap(|m| eprintln!("log: {m}"));
    }

    let title = CString::new("Nuvio").expect("a static title");
    let ask = OpenAsk {
        title: &title,
        placement: Placement::Desktop,
        high_dpi: true,
    };
    let win = unsafe { Window::open(&mt, &hooks, &ask) }.expect("window");
    win.set_swap_interval(1);

    // The renderer, in the app core's order: the window and its context first, then the programs.
    nuvio_gfx::gfx::init_gl().expect("gfx: init_gl");
    nuvio_gfx::text::init_text().expect("gfx: init_text");
    nuvio_gfx::gfx::init_image().expect("gfx: init_image");
    nuvio_gfx::gfx::init_blur();

    // The interface: the dispatcher over Nuvio's own host, booted at Home.
    let mut d: Dispatcher<NuvioHost> = Dispatcher::new();
    let mut rig = NuvioRig::new();
    let mut no_tap = NoTap;
    d.request(MachineId::Nav, NavOp::Root(NuvioArg::Home));

    let start = std::time::Instant::now();
    let probe = std::env::var_os("NUVIO_PROBE").is_some();
    let mut last_ms = 0u32;
    loop {
        let mut inputs: Vec<InputEvent<u32>> = Vec::new();
        let mut ev = [0u8; 128];
        let mut quit = false;
        while event::poll(&mut ev) {
            match event::decode(SdlFlavor::Stock, &ev) {
                Some(Decoded::Quit) => quit = true,
                Some(Decoded::Key { state, sym, .. }) if (state & 0xff) == KEY_DOWN => {
                    if sym == SDLK_ESCAPE {
                        quit = true;
                    }
                    let edge = if state & KEY_REPEAT != 0 {
                        Edge::Repeat
                    } else {
                        Edge::Down
                    };
                    inputs.push(InputEvent {
                        at: nuvio_machine::machine::Tick {
                            ms: last_ms,
                            dt_us: 16_667,
                        },
                        source: Source::Sdl,
                        kind: InputKind::Key {
                            key: machine_key(sym),
                            sym,
                            wcode: 0,
                            edge,
                            at_edge: false,
                        },
                    });
                }
                _ => {}
            }
        }
        if quit {
            break;
        }

        // The frame: logic first, then — when the nav presented — the clear, the present gate,
        // the prepare pass and the draw walk, through the real Painter into the context above.
        // Idle frames (no damage) clear and swap NOTHING: a settled screen keeps the window's
        // last frame, exactly as the app core's idle loop does.
        let (tick, ms) = frame_tick(start, last_ms);
        last_ms = ms;
        let mut report = d.frame_with(&mut rig, tick, inputs, Vec::new(), &mut no_tap, false);
        if report.presented {
            unsafe {
                raw::glClearColor(0.043, 0.067, 0.118, 1.0);
                raw::glClear(GL_COLOR_BUFFER_BIT);
            }
            d.present.take(tick.ms);
            d.prepare(&mut rig);
            let drawn = d.draw(&mut rig, true);
            report.drawn = drawn.drawn;
            d.present.acknowledge(tick.ms);
            // The probe reads the back buffer right after the draw walk — the frame it just
            // painted, before the swap hands it to the window.
            if probe {
                probe_pixels(&win);
            }
            win.swap();
        }
        init::delay_ms(16);
    }

    unsafe {
        win.quit();
        init::quit();
    }
    // The process end is `_exit`, never libc's exit (the app core's #1115 discipline).
    nuvio_base::process::exit_now(0);
}
