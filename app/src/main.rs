//! The Nuvio native app — first light.
//!
//! One Rust binary, no C boot shim (docs/BUILD.md's verdict): SDL init, the window and its GL
//! context through `plx_shell_sdl`, and the loop. This v0 draws a clear color and answers the
//! quit edges — the interface (`plx_gfx` + `plx_ui`) lands on top of this skeleton next.
//!
//! The composition follows the desktop platform's recipe from the vendored engine (stock SDL2,
//! no hooks around `SDL_Init`, the app owning `SDL_Quit`), minus everything Plex-shaped.

use plx_base::task::MainThread;
use plx_shell_sdl::{
    event::{self, Decoded},
    init::{self, GlProfile, InitHooks, InitSteps, SdlFlavor, SdlQuit},
    window::{OpenAsk, Placement, Window},
};
use std::ffi::CString;

/// The two GL calls v0 draws with. GLES2 has both, and declaring them here — the desktop
/// platform crate binds its VAO the same way — keeps v0 free of the renderer until the UI lands.
mod gl {
    extern "C" {
        pub fn glClearColor(r: f32, g: f32, b: f32, a: f32);
        pub fn glClear(mask: u32);
    }
}

const GL_COLOR_BUFFER_BIT: u32 = 0x4000;

/// `SDLK_ESCAPE`.
const SDLK_ESCAPE: u32 = 27;
/// The packed key state's low byte: 1 is down (auto-repeat is bit 0x100, ignored here).
const KEY_DOWN: u32 = 1;

fn main() -> ! {
    // The main-thread proof every shell call takes. v0 IS the main thread; the app core's loop
    // will prove it through the platform when the TV entry lands.
    let mt = unsafe { MainThread::assume() };

    // The desktop's own SDL state: stock SDL2's event layout, a GLES2 context (WSLg's Mesa has
    // one; the television's libmali shim answers the same ask), no hooks around `SDL_Init`, and
    // the app owning `SDL_Quit` (the television's firmware-owned quit is the LG platform's).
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
        unsafe {
            // A deep-navy panel: the first thing Nuvio's own binary paints on a television's
            // successor hardware, and on a laptop under WSLg today.
            gl::glClearColor(0.043, 0.067, 0.118, 1.0);
            gl::glClear(GL_COLOR_BUFFER_BIT);
        }
        win.swap();
        init::delay_ms(16);
    }

    unsafe {
        win.quit();
        init::quit();
    }
    // The process end is `_exit`, never libc's exit (the app core's #1115 discipline): v0 has no
    // libcrypto under live workers to upset, but the habit is the point.
    plx_base::process::exit_now(0);
}