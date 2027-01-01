//! The Nuvio native app — v2: the first real interface.
//!
//! One Rust binary, no C boot shim (docs/BUILD.md's verdict). v1 proved the renderer; v2 runs
//! Nuvio's own screen — [`screen::NuvioScreen`], three focusable rows over the machine — through
//! the `nuvio_ui` dispatcher and the `nuvio_machine` engine, with the real Painter over the real
//! GL context. The platform owns the window and the loop: the desktop simulator drives SDL
//! ([`sdl`]); the television drives webos_wayland ([`wayland`], behind the `wayland` feature).
//! Both feed the same [`paint`] frame into the same GLES2 context.
//!
//! Fonts resolve through `nuvio_base::paths::in_app_dir` — on a desktop that is
//! `$PLXNATIVE_APP_DIR` (point it at the repo's `pkg/`), on a television the install directory.

mod bench;
mod cache;
mod components;
#[cfg(feature = "wayland")]
mod controls;
mod crash;
mod history;
#[cfg(feature = "wayland")]
mod input;
mod lamplight;
mod library;
mod motion;
mod platform;
mod pointer;
mod prefs;
mod profile;
mod screen;
mod shelves;
mod skip;
// The glibc 2.12 `getauxval` fallback for the television target (inert elsewhere).
mod compat;
#[cfg(feature = "wayland")]
mod s2;
#[cfg(all(feature = "sim", not(feature = "wayland")))]
mod sdl;
#[cfg(all(not(feature = "sim"), not(feature = "wayland")))]
compile_error!("enable either the `sim` feature (desktop simulator, SDL) or `wayland` (TV shell)");
mod torbox_ui;
#[cfg(feature = "wayland")]
mod wayland;

use nuvio_machine::machine::{Edge, InputEvent, InputKind, MachineId, NavOp, Tick};
use nuvio_ui::dispatch::{Dispatcher, NoTap};
use screen::{NuvioArg, NuvioHost, NuvioRig};
use std::os::raw::c_void;

#[cfg(all(feature = "sim", not(feature = "wayland")))]
use sdl::run;
#[cfg(feature = "wayland")]
use wayland::run;

/// The GLES2 entry points the frame and the probe call. The platform makes the context current
/// before any of them runs.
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
    }
}

const GL_COLOR_BUFFER_BIT: u32 = 0x4000;
const GL_RGBA: u32 = 0x1908;
const GL_UNSIGNED_BYTE: u32 = 0x1401;

fn main() -> ! {
    crash::install_panic_logger();
    prefs::load();
    profile::mark("main start");
    run()
}

/// The renderer, in the app core's order: the programs, over the context the platform made current.
fn init_renderer() {
    nuvio_gfx::gfx::init_gl().expect("gfx: init_gl");
    profile::mark("init: init_gl");
    nuvio_gfx::text::init_text().expect("gfx: init_text");
    profile::mark("init: init_text");
    nuvio_gfx::gfx::init_image().expect("gfx: init_image");
    profile::mark("init: init_image");
    lamplight::init();
    profile::mark("init: lamplight");
}

/// The interface: the dispatcher over Nuvio's own host, booted at Home.
fn boot() -> (Dispatcher<NuvioHost>, NuvioRig, torbox_ui::Shared) {
    let mut d: Dispatcher<NuvioHost> = Dispatcher::new();
    let shared = torbox_ui::new_shared();
    let rig = NuvioRig::new(shared.clone());
    d.request(MachineId::Nav, NavOp::Root(NuvioArg::Home));
    (d, rig, shared)
}

/// Deliver a model revision change to the screen: the worker bumped the shared TorBox model, so
/// the dispatcher gets a store landing and the screen invalidates its frame.
pub(crate) fn sync_model(
    d: &mut Dispatcher<NuvioHost>,
    shared: &torbox_ui::Shared,
    last_rev: &mut u32,
) {
    let revision = shared
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .revision as u32;
    if revision != *last_rev {
        *last_rev = revision;
        d.store_changed(nuvio_machine::machine::StoreOrd(0), revision);
    }
}

/// One frame: logic first, then — when the nav presented — the clear, the present gate, the
/// prepare pass and the draw walk, through the real Painter into the current context. Returns
/// whether the frame drew, so the platform can probe and swap. Idle frames (no damage) clear and
/// draw NOTHING: a settled screen keeps the window's last frame, exactly as the app core's idle
/// loop does.
fn paint(
    d: &mut Dispatcher<NuvioHost>,
    rig: &mut NuvioRig,
    tick: Tick,
    inputs: Vec<InputEvent<u32>>,
) -> bool {
    // The UI barrier: a panic inside one frame must not take down the native app (the television
    // launcher discards stderr). The panic hook writes the message/backtrace and the failing page
    // crumb to the crash log; the frame is dropped and the next tick redraws from state.
    let had_press = inputs.iter().any(|event| {
        matches!(
            event.kind,
            InputKind::Key {
                edge: Edge::Down | Edge::Repeat,
                ..
            }
        )
    });
    let frame_start = std::time::Instant::now();
    let presented = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        paint_frame(d, rig, tick, inputs)
    }))
    .unwrap_or(false);
    if presented && profile::enabled() {
        let paint_ms = frame_start.elapsed().as_secs_f64() as f32 * 1000.0;
        profile::record_frame(paint_ms);
        if had_press {
            profile::record_input_latency(paint_ms.round() as u32);
        }
    }
    presented
}

fn paint_frame(
    d: &mut Dispatcher<NuvioHost>,
    rig: &mut NuvioRig,
    tick: Tick,
    inputs: Vec<InputEvent<u32>>,
) -> bool {
    // Springs report motion into a collector that only this clears. Without it the first spring to
    // move leaves the flag set, and a settled screen redraws at full rate for good.
    nuvio_machine::motion::report::frame_begin(tick.dt());
    let mut no_tap = NoTap;
    let report = d.frame_with(rig, tick, inputs, Vec::new(), &mut no_tap, false);
    if !report.presented {
        return false;
    }
    unsafe {
        raw::glClearColor(0.0, 0.0, 0.0, 1.0);
        raw::glClear(GL_COLOR_BUFFER_BIT);
    }
    d.present.take(tick.ms);
    d.prepare(rig);
    d.draw(rig, true);
    d.present.acknowledge(tick.ms);
    true
}

/// The one-shot `NUVIO_PROBE` proof: read the `dw` x `dh` back buffer right after the draw walk —
/// the frame it just painted, before the swap hands it to the window — and answer numerically
/// whether the interface painted. The centre pixel is the panel (not the clear navy), and the
/// frame holds bright ink (the rows and the heading).
fn probe_pixels(dw: i32, dh: i32) -> ! {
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
