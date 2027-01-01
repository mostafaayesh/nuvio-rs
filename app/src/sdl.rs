//! The desktop simulator's loop: SDL2 owns the window, the GLES2 context and the event queue, and
//! SDL keys become machine inputs. The television build runs [`crate::wayland`] instead.

use crate::screen::frame_tick;
use crate::{boot, init_renderer, paint, probe_pixels};
use nuvio_base::task::MainThread;
use nuvio_machine::machine::{Edge, InputEvent, InputKind, Key, Source, Tick};
use nuvio_shell_sdl::{
    event::{self, Decoded, PointerEdge},
    init::{self, GlProfile, InitHooks, InitSteps, SdlFlavor, SdlQuit},
    window::{OpenAsk, Placement, Window},
};
use std::ffi::CString;
use std::os::raw::c_void;

extern "C" {
    fn SDL_GL_GetDrawableSize(window: *mut c_void, w: *mut i32, h: *mut i32);
}

/// SDL's sym codes for the keys the interface answers (the shell crate hands them over raw).
const SDLK_ESCAPE: u32 = 0x1B;
const SDLK_BACKSPACE: u32 = 0x08;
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

/// The mouse stands in for the Magic Remote.
fn forward_mouse(event: &Decoded) {
    match *event {
        Decoded::Pointer { x, y, edge } => match edge {
            PointerEdge::Move => crate::pointer::move_cursor(x, y),
            PointerEdge::Down => crate::pointer::click(x, y),
            PointerEdge::Up => {}
        },
        Decoded::Wheel { dy } if dy != 0 => {
            let c = crate::pointer::cursor();
            // SDL counts up as positive; Wayland, which the screens follow, counts down.
            crate::pointer::scroll(c.x, c.y, -dy as f32);
        }
        // Any key hands over to the arrow keys, as on the television.
        Decoded::Key { state, .. } if (state & 0xff) == KEY_DOWN => crate::pointer::hide_cursor(),
        _ => {}
    }
}

fn machine_key(sym: u32) -> Key {
    match sym {
        SDLK_UP => Key::Up,
        SDLK_DOWN => Key::Down,
        SDLK_LEFT => Key::Left,
        SDLK_RIGHT => Key::Right,
        SDLK_RETURN | SDLK_KP_ENTER | SDLK_SPACE => Key::Ok,
        SDLK_ESCAPE => Key::Back,
        SDLK_BACKSPACE => Key::Back,
        _ => Key::Other,
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "legacy draw/handler function; split tracked in docs/QUALITY-BASELINE.md"
)]
pub fn run() -> ! {
    // The main-thread proof every shell call takes: this loop IS the main thread.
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
    crate::profile::mark("sdl: SDL init");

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
    crate::profile::mark("sdl: window+GL");

    // Boot the model first: the Home catalog fetch runs in the background while the renderer
    // initializes, shaving network latency off the launch.
    let (mut d, mut rig, shared) = boot();
    crate::profile::mark("sdl: boot");
    init_renderer();

    let start = std::time::Instant::now();
    let probe = std::env::var_os("NUVIO_PROBE").is_some();
    let mut first_frame = true;
    let mut last_ms = 0u32;
    let mut last_rev = 0u32;
    let mut bench = crate::bench::Bench::from_env();
    loop {
        let mut inputs: Vec<InputEvent<u32>> = Vec::new();
        let mut ev = [0u8; 128];
        let mut quit = false;
        while event::poll(&mut ev) {
            let decoded = event::decode(SdlFlavor::Stock, &ev);
            if let Some(event) = &decoded {
                forward_mouse(event);
            }
            match decoded {
                Some(Decoded::Quit) => quit = true,
                Some(Decoded::Key { state, sym, .. }) if (state & 0xff) == KEY_DOWN => {
                    // Escape is Back in the simulator too (the window close button quits instead).
                    let search_open = {
                        let model = shared
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner());
                        model.page == crate::torbox_ui::Page::Search
                    };
                    if search_open {
                        match sym {
                            SDLK_BACKSPACE => {
                                crate::torbox_ui::backspace_text(&shared);
                                continue;
                            }
                            SDLK_RETURN | SDLK_KP_ENTER => {
                                inputs.push(InputEvent {
                                    at: Tick {
                                        ms: last_ms,
                                        dt_us: 16_667,
                                    },
                                    source: Source::Sdl,
                                    kind: InputKind::Key {
                                        key: Key::Ok,
                                        sym,
                                        wcode: 0,
                                        edge: Edge::Down,
                                        at_edge: false,
                                    },
                                });
                                continue;
                            }
                            SDLK_ESCAPE => {
                                inputs.push(InputEvent {
                                    at: Tick {
                                        ms: last_ms,
                                        dt_us: 16_667,
                                    },
                                    source: Source::Sdl,
                                    kind: InputKind::Key {
                                        key: Key::Back,
                                        sym,
                                        wcode: 0,
                                        edge: Edge::Down,
                                        at_edge: false,
                                    },
                                });
                                continue;
                            }
                            _ => {}
                        }
                        if !matches!(sym, SDLK_UP | SDLK_DOWN | SDLK_LEFT | SDLK_RIGHT)
                            && (0x20..=0x7E).contains(&sym)
                        {
                            if let Some(ch) = char::from_u32(sym) {
                                let mut buf = [0u8; 4];
                                crate::torbox_ui::type_text(&shared, ch.encode_utf8(&mut buf));
                            }
                            continue;
                        }
                    }
                    let edge = if state & KEY_REPEAT != 0 {
                        Edge::Repeat
                    } else {
                        Edge::Down
                    };
                    inputs.push(InputEvent {
                        at: Tick {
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

        let (tick, ms) = frame_tick(start, last_ms);
        last_ms = ms;
        crate::sync_model(&mut d, &shared, &mut last_rev);
        inputs.extend(bench.events(ms));
        if bench.finished(ms) {
            break;
        }
        if let Some(request) = crate::torbox_ui::take_playback(&shared) {
            let _ = request.into_url();
            crate::torbox_ui::playback_finished(
                &shared,
                Some("Playback is available on the television build only.".into()),
                None,
            );
            continue;
        }
        if paint(&mut d, &mut rig, tick, inputs) {
            if first_frame {
                first_frame = false;
                crate::profile::mark("sdl: first frame drawn");
            }
            if probe {
                let (mut dw, mut dh) = (0i32, 0i32);
                unsafe { SDL_GL_GetDrawableSize(win.raw(), &mut dw, &mut dh) };
                probe_pixels(dw, dh);
            }
            win.swap();
        }
        init::delay_ms(16);
    }

    // Sample the live process before the window and SDL context are torn down.
    crate::profile::finalize();
    unsafe {
        win.quit();
        init::quit();
    }
    // The process end is `_exit`, never libc's exit (the app core's #1115 discipline).
    nuvio_base::process::exit_now(0);
}
