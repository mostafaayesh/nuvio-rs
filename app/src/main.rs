//! The Nuvio native app — v1: the first drawn panel.
//!
//! One Rust binary, no C boot shim (docs/BUILD.md's verdict): SDL init, the window and its GL
//! context through `nuvio_shell_sdl`, the renderer through `nuvio_gfx` (the app core's boot
//! order — window first, then `init_gl`/`init_text`), and the loop. v1 draws one panel with the
//! design system's own inks and two lines of app-font text; the interface (`nuvio_ui` screens
//! over the machine) lands on top of this next.
//!
//! Fonts resolve through `nuvio_base::paths::in_app_dir` — on a desktop that is
//! `$PLXNATIVE_APP_DIR` (point it at the repo's `pkg/`), on a television the install directory.

use nuvio_base::task::MainThread;
use nuvio_gfx::{
    gfx::{self, Zoom},
    text,
};
use nuvio_shell_sdl::{
    event::{self, Decoded},
    init::{self, GlProfile, InitHooks, InitSteps, SdlFlavor, SdlQuit},
    window::{OpenAsk, Placement, Window},
};
use nuvio_ui::theme;
use std::ffi::CString;
use std::os::raw::c_void;

/// The GL and SDL queries v1 draws with. GLES2 has the first two; the drawable-size query is how
/// the canvas fits a real display (HiDPI, WSLg) instead of assuming 1920x1080. `glReadPixels`
/// serves the one-shot `NUVIO_PROBE` proof.
mod raw {
    use std::os::raw::{c_int, c_void};

    extern "C" {
        pub fn glClearColor(r: f32, g: f32, b: f32, a: f32);
        pub fn glClear(mask: u32);
        pub fn glReadPixels(x: c_int, y: c_int, w: c_int, h: c_int, format: u32, type_: u32, pixels: *mut c_void);
        pub fn SDL_GL_GetDrawableSize(window: *mut c_void, w: *mut i32, h: *mut i32);
    }
}

const GL_COLOR_BUFFER_BIT: u32 = 0x4000;
const GL_RGBA: u32 = 0x1908;
const GL_UNSIGNED_BYTE: u32 = 0x1401;

/// `SDLK_ESCAPE`.
const SDLK_ESCAPE: u32 = 27;
/// The packed key state's low byte: 1 is down (auto-repeat is bit 0x100, ignored here).
const KEY_DOWN: u32 = 1;

/// The interface is authored at the canvas (the television's panel); a desktop drawable of any
/// size scales to fill it.
fn drawable_scale(win: &Window) -> f32 {
    let (mut w, mut h) = (0i32, 0i32);
    unsafe { raw::SDL_GL_GetDrawableSize(win.raw(), &mut w, &mut h) };
    let canvas = nuvio_base::surface::LOGICAL_W as f32;
    if w <= 0 {
        return 1.0;
    }
    (w as f32 / canvas).min(h as f32 / nuvio_base::surface::LOGICAL_H as f32)
}

/// The one-shot `NUVIO_PROBE` proof: read the framebuffer after ten drawn frames and answer two
/// questions numerically — did the panel paint (the centre pixel is the panel ink), and did the
/// app font render (the title box holds bright ink; a missing face leaves the box panel-coloured).
/// GL's origin is bottom-left, so the top-space boxes convert.
fn probe_pixels(win: &Window, scale: f32) -> ! {
    let (mut dw, mut dh) = (0i32, 0i32);
    unsafe { raw::SDL_GL_GetDrawableSize(win.raw(), &mut dw, &mut dh) };
    let mut buf = vec![0u8; (dw as usize) * (dh as usize) * 4];
    unsafe { raw::glReadPixels(0, 0, dw, dh, GL_RGBA, GL_UNSIGNED_BYTE, buf.as_mut_ptr() as *mut c_void) };

    let at = |x: i32, y: i32| {
        let i = (x as usize + y as usize * dw as usize) * 4;
        (buf[i], buf[i + 1], buf[i + 2], buf[i + 3])
    };
    let centre = at(dw / 2, dh / 2);
    println!("probe centre: {centre:?} (panel ink is 16,22,37)");

    let s = scale;
    let cw = nuvio_base::surface::LOGICAL_W as f32 * s;
    let chh = nuvio_base::surface::LOGICAL_H as f32 * s;
    let ph = 480.0 * s;
    let py = (chh - ph) * 0.5;
    let title_top = py + ph * 0.30;
    let x0 = (cw * 0.5 - 350.0 * s).max(0.0) as i32;
    let x1 = (cw * 0.5 + 350.0 * s).min(dw as f32) as i32;
    let y_lo = (dh - (title_top + 130.0 * s) as i32).max(0);
    let y_hi = (dh - title_top as i32).max(0).min(dh);
    let mut max_lum = 0u8;
    let mut bright = 0usize;
    for y in y_lo..y_hi {
        for x in x0..x1 {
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
    println!("probe title box: max_lum={max_lum} bright_pixels={bright} (a rendered face is >200 with hundreds of bright pixels)");
    nuvio_base::process::exit_now(0);
}

fn main() -> ! {
    // The main-thread proof every shell call takes. v1 IS the main thread; the app's own loop
    // proves it through the platform when the television entry lands.
    let mt = unsafe { MainThread::assume() };

    // The desktop's own SDL state: stock SDL2's event layout, a GLES2 context (WSLg's Mesa has
    // one; the television's libmali shim answers the same ask), no hooks around `SDL_Init`, and
    // the app owning `SDL_Quit` (the firmware-owned quit is the LG platform's).
    let hooks = InitHooks {
        steps: InitSteps::NONE,
        flavor: SdlFlavor::Stock,
        gl: GlProfile::Es2,
        quit: SdlQuit::App,
    };
    unsafe { init::init(&mt, &hooks) }.expect("SDL init");
    init::request_gl(&mt, hooks.gl);

    let title = CString::new("Nuvio").expect("a static title");
    let ask = OpenAsk { title: &title, placement: Placement::Desktop, high_dpi: true };
    let win = unsafe { Window::open(&mt, &hooks, &ask) }.expect("window");
    win.set_swap_interval(1);

    // The renderer, in the app core's order: the window and its context first, then the programs.
    gfx::init_gl().expect("gfx: init_gl");
    text::init_text().expect("gfx: init_text");
    let scale = drawable_scale(&win);

    // The strings, hoisted: v1 allocates them once, not per frame.
    let heading = CString::new("Nuvio").expect("a literal");
    let sub = CString::new("native webOS  -  first panel").expect("a literal");
    let panel = [0.063, 0.086, 0.145, 1.0f32]; // a lift over the page navy

    let probe = std::env::var_os("NUVIO_PROBE").is_some();
    let mut frames = 0u32;
    loop {
        let mut ev = [0u8; 128];
        let mut quit = false;
        while event::poll(&mut ev) {
            match event::decode(SdlFlavor::Stock, &ev) {
                Some(Decoded::Quit) => quit = true,
                Some(Decoded::Key { state, sym, .. }) if (state & 0xff) == KEY_DOWN && sym == SDLK_ESCAPE => {
                    quit = true
                }
                _ => {}
            }
        }
        if quit {
            break;
        }

        text::begin_frame();
        unsafe {
            // The page: the deep navy v0 cleared with.
            raw::glClearColor(0.043, 0.067, 0.118, 1.0);
            raw::glClear(GL_COLOR_BUFFER_BIT);

            // The panel, centered on the canvas and scaled to the drawable.
            let s = scale;
            let (pw, ph) = (900.0 * s, 480.0 * s);
            let px = (nuvio_base::surface::LOGICAL_W as f32 * s - pw) * 0.5;
            let py = (nuvio_base::surface::LOGICAL_H as f32 * s - ph) * 0.5;
            gfx::draw_rect(px, py, pw, ph, 0.0, 24.0 * s, panel.as_ptr(), panel.as_ptr(), 0.0, 1.0);

            // The two lines, in the design system's own inks: heading and secondary, centered.
            let cx = nuvio_base::surface::LOGICAL_W as f32 * s * 0.5;
            text::draw_text(
                heading.as_ptr(),
                cx,
                py + ph * 0.30,
                (96.0 * s) as i32,
                theme::TEXT_PRIMARY.as_ptr(),
                1,
                1,
                Zoom::NONE,
            );
            text::draw_text(
                sub.as_ptr(),
                cx,
                py + ph * 0.56,
                (30.0 * s) as i32,
                theme::TEXT_SECONDARY.as_ptr(),
                1,
                0,
                Zoom::NONE,
            );
        }
        if probe && frames >= 10 {
            probe_pixels(&win, scale);
        }
        frames += 1;
        win.swap();
        init::delay_ms(16);
    }

    unsafe {
        win.quit();
        init::quit();
    }
    // The process end is `_exit`, never libc's exit (the app core's #1115 discipline).
    nuvio_base::process::exit_now(0);
}