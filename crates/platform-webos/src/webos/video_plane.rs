//! The native display-plane binding, in pure Rust — the port of `engine/src/video_plane.c`.
//!
//! Decoded video does not reach the panel by itself: something has to tell the TV to punch a hole
//! in the compositor and route the pipeline's sink into it. LG changed how, exactly once, at
//! webOS 5.0 — and the two mechanisms are complementary across every firmware, never both:
//!
//!   webOS 2.2.3 .. 4.10.0   libAcbAPI.so.1 present, SDL exports no exported-window entry points
//!   webOS 5.3.1 .. 11.2.0   libAcbAPI.so.1 DELETED, SDL exports all five of them
//!
//! (Verified against 14 real firmware inventories.) Both are resolved at RUNTIME and picked:
//! libAcbAPI is dlopen'd rather than linked because a DT_NEEDED entry for a library that does not
//! exist kills the process at exec(), before main; the SDL names are dlsym'd out of the
//! already-loaded libSDL2 because naming them at link time would make the binary demand symbols
//! that webOS 4.5 does not have.
//!
//! NOTHING BELOW THE RESOLUTION IS DEVICE-VERIFIED ON WEBOS 5. The symbols are proven present and
//! the call shapes come from the two implementations that ship (Kodi and mariotaku's ss4s). Treat
//! `VP_EXPORTED` as untested code that is known to compile and known to be calling the right names.
//!
//! The port keeps the C's disciplines verbatim: the no-fallback-id refusal in `acb_create`, the
//! 3-arg taskId ABI (a 2-arg call leaves garbage in r2 and segfaults), the optional-symbol gate
//! (a missing `setMediaAudioData`/`connectDass` never refuses ACB), the unload task's own slot
//! (a library build may store the id after returning), and the atmos descriptor's jsoncpp shape.

use nuvio_base::eventlog;
use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_int, c_long, c_void};
use std::sync::atomic::{AtomicI32, AtomicIsize, Ordering};
use std::sync::OnceLock;

/// `long` is the handle/task width on both supported targets (armv7: 32, x86_64: 64) and `isize`
/// matches it on both — the atomics below state handles as `isize`.
const _: () = assert!(std::mem::size_of::<c_long>() == std::mem::size_of::<isize>());

extern "C" {
    fn dlopen(path: *const c_char, flags: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
}

const RTLD_NOW: c_int = 2;
const RTLD_GLOBAL: c_int = 256;
/// `RTLD_DEFAULT` on glibc: the global scope of already-loaded libraries.
const RTLD_DEFAULT: *mut c_void = std::ptr::null_mut();

/// Neither: video cannot be displayed, but the app still runs.
pub const VP_NONE: c_int = 0;
/// webOS 2.2.3 .. 4.10.0 — libAcbAPI.so.1.
pub const VP_ACB: c_int = 1;
/// webOS 5.3.1 .. 11.2.0 — the SDL exported-window entries.
pub const VP_EXPORTED: c_int = 2;

/// The webOS 5 exported-window type. The real header spells the constant EXPORED, not EXPORTED
/// (LG's typo, present verbatim in the NDK's SDL_webOS.h); the literal avoids inheriting it.
const VP_EXPORTED_TYPE_VIDEO: c_int = 0;

/// Same layout as SDL_Rect, which has been four ints since SDL2 existed.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct VpRect {
    x: c_int,
    y: c_int,
    w: c_int,
    h: c_int,
}

// ---------------------------------------------------------------------------------------------
// the resolved tables
// ---------------------------------------------------------------------------------------------

type AcbCallback = unsafe extern "C" fn(c_long, c_long, c_long, c_long, c_long, *const c_char);
type AcbCreate = unsafe extern "C" fn() -> c_long;
type AcbInitialize = unsafe extern "C" fn(c_long, c_int, *const c_char, AcbCallback) -> c_int;
type AcbSetSinkType = unsafe extern "C" fn(c_long, c_int) -> c_int;
type AcbSetMediaId = unsafe extern "C" fn(c_long, *const c_char) -> c_int;
type AcbSetMediaVideoData = unsafe extern "C" fn(c_long, *const c_char, *mut c_long) -> c_int;
type AcbSetState = unsafe extern "C" fn(c_long, c_int, c_int, *mut c_long) -> c_int;
type AcbSetDisplayWindow =
    unsafe extern "C" fn(c_long, c_long, c_long, c_long, c_long, c_int, *mut c_long) -> c_int;
type AcbSetMediaAudioData = unsafe extern "C" fn(c_long, *const c_char, *mut c_long) -> c_int;
type AcbConnectDass = unsafe extern "C" fn(c_long, c_int, *mut c_long) -> c_int;

struct AcbFns {
    create: AcbCreate,
    initialize: AcbInitialize,
    set_sink_type: AcbSetSinkType,
    set_media_id: AcbSetMediaId,
    set_media_video_data: AcbSetMediaVideoData,
    set_state: AcbSetState,
    set_display_window: AcbSetDisplayWindow,
    /// OPTIONAL — `AcbAPI_setMediaAudioData` is exported on webOS 3.9.2/4.4.2/4.10.0 but NOT on
    /// 2.2.3/3.4.0; it is deliberately absent from the all-present gate (a Dolby Atmos read-out
    /// is not worth a black screen). See [`acb_send_atmos`].
    set_media_audio_data: Option<AcbSetMediaAudioData>,
    /// Optional experiment, never part of the required gate.
    connect_dass: Option<AcbConnectDass>,
}

type SdlCreateWindow = unsafe extern "C" fn(c_int) -> *const c_char;
type SdlSetWindow = unsafe extern "C" fn(*const c_char, *const VpRect, *const VpRect) -> c_int;
type SdlDestroyWindow = unsafe extern "C" fn(*const c_char);

#[derive(Default)]
struct SdlFns {
    create_exported_window: Option<SdlCreateWindow>,
    set_exported_window: Option<SdlSetWindow>,
    destroy_exported_window: Option<SdlDestroyWindow>,
}

/// The position and visibility pointers for an exported window the app created itself through
/// `wl_webos_foreign` (the Wayland shell), instead of SDL's `SDL_webOS*ExportedWindow` entries.
pub type VpPlaceFn = unsafe extern "C" fn(c_int, c_int, c_int, c_int, c_int, c_int) -> c_int;
/// The destroy callback paired with [`VpPlaceFn`].
pub type VpDestroyFn = unsafe extern "C" fn();

#[derive(Clone, Copy, Default)]
struct InstalledFns {
    place: Option<VpPlaceFn>,
    destroy: Option<VpDestroyFn>,
}

static INSTALLED: OnceLock<InstalledFns> = OnceLock::new();

struct Fns {
    acb: Option<AcbFns>,
    sdl: SdlFns,
}

static FNS: OnceLock<Fns> = OnceLock::new();
/// -1 = not yet resolved; else a `VP_*` value.
static MODE: AtomicI32 = AtomicI32::new(-1);

/// One dlsym, as a typed function pointer. Resolution runs once, so the name's CString is never
/// on a hot path. The transmute happens at the call site with the concrete fn type — a generic
/// transmute is rejected there (the target's size is not fixed in generic context). The macro
/// REQUIRES an unsafe context around its expansion (it calls `dlsym` and transmutes).
macro_rules! sym {
    ($lib:expr, $name:expr, $ty:ty) => {{
        let __c = CString::new($name).expect("a symbol name is a literal");
        let __p = dlsym($lib, __c.as_ptr());
        if __p.is_null() {
            None
        } else {
            Some(std::mem::transmute::<*mut c_void, $ty>(__p))
        }
    }};
}

fn resolve_fns() -> Fns {
    // ACB first: on a 4.x set it is the only path, and probing SDL there costs five failed
    // lookups. RTLD_NOW so a half-usable library is rejected here rather than mid-playback.
    let lib = unsafe {
        let name = CString::new("libAcbAPI.so.1").expect("a literal");
        dlopen(name.as_ptr(), RTLD_NOW | RTLD_GLOBAL)
    };
    if !lib.is_null() {
        unsafe {
            let create = sym!(lib, "AcbAPI_create", AcbCreate);
            let initialize = sym!(lib, "AcbAPI_initialize", AcbInitialize);
            let set_sink_type = sym!(lib, "AcbAPI_setSinkType", AcbSetSinkType);
            let set_media_id = sym!(lib, "AcbAPI_setMediaId", AcbSetMediaId);
            let set_media_video_data = sym!(lib, "AcbAPI_setMediaVideoData", AcbSetMediaVideoData);
            let set_state = sym!(lib, "AcbAPI_setState", AcbSetState);
            let set_display_window = sym!(lib, "AcbAPI_setDisplayWindow", AcbSetDisplayWindow);
            // The two OPTIONAL pointers: never part of the gate below.
            let set_media_audio_data = sym!(lib, "AcbAPI_setMediaAudioData", AcbSetMediaAudioData);
            let connect_dass = sym!(lib, "AcbAPI_connectDass", AcbConnectDass);
            // Every REQUIRED pointer, checked. `destroy` and the two unused SDL crop/property
            // pointers are deliberately NOT resolved: add one here only when something calls it.
            if let (
                Some(create),
                Some(initialize),
                Some(set_sink_type),
                Some(set_media_id),
                Some(set_media_video_data),
                Some(set_state),
                Some(set_display_window),
            ) = (
                create,
                initialize,
                set_sink_type,
                set_media_id,
                set_media_video_data,
                set_state,
                set_display_window,
            ) {
                eventlog::log("vplane: ACB (webOS 4.x)");
                return Fns {
                    acb: Some(AcbFns {
                        create,
                        initialize,
                        set_sink_type,
                        set_media_id,
                        set_media_video_data,
                        set_state,
                        set_display_window,
                        set_media_audio_data,
                        connect_dass,
                    }),
                    sdl: SdlFns::default(),
                };
            }
            eventlog::log("vplane: libAcbAPI.so.1 opened but is missing entry points");
        }
    }

    // RTLD_DEFAULT: libSDL2 is a normal DT_NEEDED dependency, so its symbols are already in the
    // global scope. This asks "did the SDL that actually loaded bring these" — the NDK's sysroot
    // copy carries stub bodies, so a link-time check would have said yes on every device.
    let sdl = SdlFns {
        create_exported_window: unsafe {
            sym!(
                RTLD_DEFAULT,
                "SDL_webOSCreateExportedWindow",
                SdlCreateWindow
            )
        },
        set_exported_window: unsafe {
            sym!(RTLD_DEFAULT, "SDL_webOSSetExportedWindow", SdlSetWindow)
        },
        destroy_exported_window: unsafe {
            sym!(
                RTLD_DEFAULT,
                "SDL_webOSDestroyExportedWindow",
                SdlDestroyWindow
            )
        },
    };
    if sdl.create_exported_window.is_some() && sdl.set_exported_window.is_some() {
        eventlog::log("vplane: SDL exported window (webOS 5+)");
        return Fns { acb: None, sdl };
    }

    eventlog::log("vplane: NONE — no libAcbAPI and no SDL exported window; video cannot be shown");
    Fns {
        acb: None,
        sdl: SdlFns::default(),
    }
}

/// Install an exported window id the application obtained itself (the `wl_webos_foreign` route on
/// webOS 5+ when SDL is not the shell). Must run before anything reads [`vp_mode`] or creates a
/// window; the id is copied into the plane's own buffer and later returned by [`vp_create_window`].
pub unsafe fn install_exported_window(
    id: &str,
    place: Option<VpPlaceFn>,
    destroy: Option<VpDestroyFn>,
) {
    let bytes = id.as_bytes();
    let n = bytes.len().min(WINDOW_ID_LEN - 1);
    unsafe {
        let base = std::ptr::addr_of_mut!(WINDOW_ID) as *mut u8;
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), base, n);
        *base.add(n) = 0;
    }
    if INSTALLED.set(InstalledFns { place, destroy }).is_err() {
        eventlog::log("vplane: install_exported_window called twice; first id kept");
        return;
    }
    eventlog::log(&format!("vplane: installed app-exported windowId={id}"));
}

/// The video-plane mode, resolved once.
pub unsafe fn vp_mode() -> c_int {
    if INSTALLED.get().is_some() {
        return VP_EXPORTED;
    }
    let m = MODE.load(Ordering::Acquire);
    if m >= 0 {
        return m;
    }
    let fns = FNS.get_or_init(resolve_fns);
    let mode = if fns.acb.is_some() {
        VP_ACB
    } else if fns.sdl.create_exported_window.is_some() {
        VP_EXPORTED
    } else {
        VP_NONE
    };
    MODE.store(mode, Ordering::Release);
    mode
}

fn fns() -> &'static Fns {
    FNS.get()
        .expect("vp_mode() resolves the tables before any verb runs")
}

// ---------------------------------------------------------------------------------------------
// the exported window (VP_EXPORTED)
// ---------------------------------------------------------------------------------------------

/// Our copy of SDL's window id. SDL hands back a pointer whose ownership and lifetime LG does not
/// document, so [`vp_create_window`] copies it immediately (ss4s does the same). The buffer is
/// touched by the control path only (create/place/destroy), never by a callback — the C's
/// single-threaded discipline, kept. Access is through `addr_of!`/`addr_of_mut!` raw pointers: a
/// `static mut` handed out as a shared reference is the error this port refuses.
static mut WINDOW_ID: [u8; 64] = [0u8; 64];
const WINDOW_ID_LEN: usize = 64;

fn window_id_ptr() -> *const c_char {
    // `addr_of!` is safe — it takes the address without creating a reference; no unsafe block here.
    std::ptr::addr_of!(WINDOW_ID) as *const c_char
}

fn window_id_empty() -> bool {
    unsafe { *(std::ptr::addr_of!(WINDOW_ID) as *const u8) == 0 }
}

/// Create the exported window and return its compositor-assigned id, or NULL. VP_EXPORTED only.
///
/// Must be called BEFORE Load, because the id has to travel inside the Load payload as
/// `option.windowId` — that string is the whole of the binding on webOS 5.
pub unsafe fn vp_create_window() -> *const c_char {
    if vp_mode() != VP_EXPORTED {
        return std::ptr::null();
    }
    if INSTALLED.get().is_some() {
        // The app created the exported window; its id is already in WINDOW_ID.
        eventlog::log(&format!("vplane: exported windowId={}", window_id()));
        return window_id_ptr();
    }
    let Some(create) = fns().sdl.create_exported_window else {
        return std::ptr::null();
    };
    let id = create(VP_EXPORTED_TYPE_VIDEO);
    if id.is_null() {
        eventlog::log("vplane: SDL_webOSCreateExportedWindow returned NULL");
        return std::ptr::null();
    }
    let bytes = CStr::from_ptr(id).to_bytes();
    let n = bytes.len().min(WINDOW_ID_LEN - 1);
    unsafe {
        let base = std::ptr::addr_of_mut!(WINDOW_ID) as *mut u8;
        std::ptr::copy_nonoverlapping(id as *const u8, base, n);
        *base.add(n) = 0;
    }
    eventlog::log(&format!("vplane: exported windowId={}", window_id()));
    window_id_ptr()
}

/// The compositor-assigned exported windowId, or "" when there is none — for the on-screen
/// diagnostics read-out. Never NULL: an empty string IS the "no window" answer.
pub unsafe fn vp_window_id() -> *const c_char {
    window_id_ptr()
}

fn window_id() -> String {
    unsafe {
        let base = std::ptr::addr_of!(WINDOW_ID) as *const u8;
        let n = (0..WINDOW_ID_LEN)
            .position(|i| *base.add(i) == 0)
            .unwrap_or(WINDOW_ID_LEN);
        String::from_utf8_lossy(std::slice::from_raw_parts(base, n)).into_owned()
    }
}

/// Place the video: source frame size -> on-screen rect. The VP_EXPORTED counterpart of
/// acb_start's setDisplayWindow, and the pair also expresses scaling.
pub unsafe fn vp_place(
    src_w: c_int,
    src_h: c_int,
    dst_x: c_int,
    dst_y: c_int,
    dst_w: c_int,
    dst_h: c_int,
) -> c_int {
    if vp_mode() != VP_EXPORTED || window_id_empty() {
        return 0;
    }
    if let Some(installed) = INSTALLED.get() {
        let rv = match installed.place {
            Some(place) => place(src_w, src_h, dst_x, dst_y, dst_w, dst_h),
            None => 0,
        };
        eventlog::log(&format!(
            "vplane: place {src_w}x{src_h} -> {dst_x},{dst_y} {dst_w}x{dst_h} rv={rv}"
        ));
        return rv;
    }
    let Some(set) = fns().sdl.set_exported_window else {
        return 0;
    };
    let src = VpRect {
        x: 0,
        y: 0,
        w: src_w,
        h: src_h,
    };
    let dst = VpRect {
        x: dst_x,
        y: dst_y,
        w: dst_w,
        h: dst_h,
    };
    let rv = set(window_id_ptr(), &src, &dst);
    eventlog::log(&format!(
        "vplane: place {src_w}x{src_h} -> {dst_x},{dst_y} {dst_w}x{dst_h} rv={rv}"
    ));
    rv
}

pub unsafe fn vp_destroy_window() {
    if !window_id_empty() {
        if let Some(installed) = INSTALLED.get() {
            if let Some(destroy) = installed.destroy {
                destroy();
            }
        } else if let Some(destroy) = fns().sdl.destroy_exported_window {
            destroy(window_id_ptr());
        }
    }
    *(std::ptr::addr_of_mut!(WINDOW_ID) as *mut u8) = 0;
}

// ---------------------------------------------------------------------------------------------
// ACB (VP_ACB): the two-handle slot table and the verbs
// ---------------------------------------------------------------------------------------------

const SINK_TYPE_MAIN: c_int = 0;
const APPSTATE_FOREGROUND: c_int = 1;
const PLAYSTATE_UNLOADED: c_int = 0;
const PLAYSTATE_LOADED: c_int = 1;
const PLAYSTATE_PLAYING: c_int = 2;
const PLAYSTATE_PAUSED: c_int = 3;

/// A process may create two handles (one per backend: Feed's at the boot, the URI engine's on
/// demand, each created and initialized once and never destroyed); [`acb_select`] moves the
/// current handle between them, and only the plane owner calls it, on the grant of a bind.
const ACB_SLOTS: usize = 2;
static SLOTS: [AtomicIsize; ACB_SLOTS] = [const { AtomicIsize::new(0) }; ACB_SLOTS];
static SLOT_INIT: [AtomicI32; ACB_SLOTS] = [const { AtomicI32::new(0) }; ACB_SLOTS];
static NSLOTS: AtomicIsize = AtomicIsize::new(0);
/// The handle every verb below addresses.
static ACB: AtomicIsize = AtomicIsize::new(0);
/// Probe-only observation of the current handle's boot initialization.
static PROBE_INIT: AtomicI32 = AtomicI32::new(0);

/// The unload task's own slot — C's `static long unload_task`, kept: setState writes nothing on
/// -2 (not registered), and a library build that stored the id after returning (only the dev
/// set's libAcbAPI is read) could not write into a dead frame. Control path, single-threaded.
static mut UNLOAD_TASK: c_long = 0;

/// The library's callback bridge: `a` is the handle `AcbAPI_create` returned for the core that
/// issued `t` (initialize binds its own handle argument as the callback's first parameter), so a
/// task id means something only together with `a`. The mailbox in `video_sink` matches the
/// UNLOADED fence on (a, t).
unsafe extern "C" fn acb_cb(
    a: c_long,
    t: c_long,
    ev: c_long,
    app: c_long,
    play: c_long,
    reply: *const c_char,
) {
    eventlog::log(&format!(
        "acb callback task={t} ev={ev} app={app} play={play} id={a}"
    ));
    super::video_sink::acb_on_event(a, t, ev, reply);
}

fn current() -> c_long {
    ACB.load(Ordering::Acquire) as c_long
}

/// Create a handle and make it current. 0 = no handle (or refused).
pub unsafe fn acb_create(app_id: *const c_char, player_type: c_int) -> c_long {
    if vp_mode() != VP_ACB {
        return 0;
    }
    let Some(acb) = &fns().acb else { return 0 };
    if NSLOTS.load(Ordering::Acquire) >= ACB_SLOTS as isize {
        eventlog::log(&format!(
            "acb create playerType={player_type} refused: both slots are taken"
        ));
        return 0;
    }
    let mut handle = (acb.create)();
    let mut init_rv: c_int = 0;
    // NO FALLBACK ID. A wrong id here binds the video plane for the WRONG application — audio
    // with a black plane, no error line anywhere. Refusing rather than guessing is what keeps
    // the pair readable together.
    if handle != 0 {
        if app_id.is_null() {
            // AND HAND BACK NOTHING: a live handle would let the bind verbs run against an
            // object the library was never told about. The handle is leaked because this build
            // resolves no `AcbAPI_destroy`; one leaked handle on an unreachable path is the
            // right trade against calling into uninitialized memory.
            eventlog::log("acb: no appId — NOT initialized and NOT returned; video will not bind");
            handle = 0;
        } else {
            init_rv = (acb.initialize)(handle, player_type, app_id, acb_cb);
            eventlog::log(&format!(
                "acb initialize playerType={player_type} rv={init_rv} callback_installed={}",
                init_rv == 1
            ));
        }
    }
    if handle == 0 {
        // The first create keeps the historical answer: no handle at all. A later one leaves the
        // handle already held alone.
        if NSLOTS.load(Ordering::Acquire) == 0 {
            ACB.store(0, Ordering::Release);
            PROBE_INIT.store(0, Ordering::Release);
        }
        return 0;
    }
    let i = NSLOTS.load(Ordering::Acquire) as usize;
    SLOTS[i].store(handle as isize, Ordering::Release);
    SLOT_INIT[i].store(init_rv, Ordering::Release);
    NSLOTS.store(i as isize + 1, Ordering::Release);
    ACB.store(handle as isize, Ordering::Release);
    PROBE_INIT.store(init_rv, Ordering::Release);
    handle
}

/// Make `handle` (a value `acb_create` returned) the one every verb addresses. 1 = it is one of
/// this process's handles and now current, 0 = unknown, nothing changed.
pub unsafe fn acb_select(handle: c_long) -> c_int {
    for i in 0..NSLOTS.load(Ordering::Acquire) as usize {
        if SLOTS[i].load(Ordering::Acquire) as c_long != handle {
            continue;
        }
        if current() != handle {
            eventlog::log(&format!("acb select handle={handle}"));
        }
        ACB.store(handle as isize, Ordering::Release);
        PROBE_INIT.store(SLOT_INIT[i].load(Ordering::Acquire), Ordering::Release);
        return 1;
    }
    0
}

/// Answers for the CURRENT handle, so it is only meaningful right after that handle's
/// `acb_create`: the plane owner reads it once per handle, which the URI gate reads afterwards.
pub unsafe fn acb_initialized() -> c_int {
    (current() != 0 && PROBE_INIT.load(Ordering::Acquire) == 1) as c_int
}

pub unsafe fn acb_probe_dass_available() -> c_int {
    (current() != 0 && fns().acb.as_ref().is_some_and(|a| a.connect_dass.is_some())) as c_int
}

pub unsafe fn acb_media_id(media_id: *const c_char) -> c_int {
    let h = current();
    if h == 0 || media_id.is_null() {
        return 0;
    }
    let Some(acb) = &fns().acb else { return 0 };
    let sink = (acb.set_sink_type)(h, SINK_TYPE_MAIN);
    let rv = (acb.set_media_id)(h, media_id);
    eventlog::log(&format!("acb probe mediaId sink_rv={sink} rv={rv}"));
    (sink == 1 && rv == 1) as c_int
}

pub unsafe fn acb_loaded() -> c_int {
    let h = current();
    if h == 0 {
        return 0;
    }
    let Some(acb) = &fns().acb else { return 0 };
    let mut task: c_long = 0;
    let rv = (acb.set_state)(h, APPSTATE_FOREGROUND, PLAYSTATE_LOADED, &mut task);
    eventlog::log(&format!("acb probe loaded rv={rv} task={task}"));
    rv
}

pub unsafe fn acb_probe_connect_dass() -> c_int {
    let h = current();
    if h == 0 {
        return 0;
    }
    let Some(acb) = &fns().acb else { return 0 };
    let Some(connect) = acb.connect_dass else {
        return 0;
    };
    let mut task: c_long = 0;
    let rv = connect(h, 0, &mut task);
    eventlog::log(&format!("acb probe connectDass mode=0 rv={rv} task={task}"));
    rv
}

pub unsafe fn acb_bind(media_id: *const c_char) {
    let _ = acb_media_id(media_id);
    let _ = acb_loaded();
}

/// Tell ACB the stream is Dolby Atmos — the AUDIO counterpart of [`acb_send_video_data`], and a
/// METADATA descriptor rather than anything resembling an audio sink. Recovered whole from this
/// television's own binaries: `libcbe.so`'s `SetDolbyAtmosInfoToACB` builds exactly this two-key
/// object and hands it to `AcbAPI_setMediaAudioData` with a NULL taskId — the path LG's own web
/// apps take. The pipeline owns the audio ES (we never hand ACB a sink); this is the descriptor
/// over the same `context` string `acb_bind` passed. Returns 1 accepted, -1 our JSON was
/// rejected client-side, -2 ACB not initialized, 0 no ACB / no symbol / no id.
///
/// The trailing newline is jsoncpp FastWriter's and is byte-for-byte what Chromium sends; the
/// `context` is interpolated as C's `%s` did (library-generated ids, never user text).
pub unsafe fn acb_send_atmos(media_id: *const c_char) -> c_int {
    let h = current();
    if h == 0 || media_id.is_null() {
        return 0;
    }
    let Some(acb) = &fns().acb else { return 0 };
    let Some(audio) = acb.set_media_audio_data else {
        return 0;
    };
    let context = CStr::from_ptr(media_id).to_string_lossy();
    let Ok(j) = CString::new(format!(
        "{{\"audio\":{{\"immersive\":\"ATMOS\"}},\"context\":\"{context}\"}}\n"
    )) else {
        return -1;
    };
    let mut task: c_long = 0;
    let rv = audio(h, j.as_ptr(), &mut task);
    eventlog::log(&format!(
        "acb setMediaAudioData rv={rv} payload={}",
        j.to_string_lossy()
    ));
    rv
}

pub unsafe fn acb_send_video_data(source_info: *const c_char) -> c_int {
    let h = current();
    if h == 0 {
        return 0;
    }
    let Some(acb) = &fns().acb else { return 0 };
    let mut task: c_long = 0;
    let rv = (acb.set_media_video_data)(h, source_info, &mut task);
    eventlog::log(&format!("acb videoData rv={rv} task={task}"));
    rv
}

/// setDisplayWindow + setState(PLAYING). `displayTask`/`playingTask` (either may be NULL) receive
/// the task id the firmware will complete each call with, ONLY when that call answered 1, else 0:
/// the plane owner matches the two completions on them. An accepted call has just written the id
/// (created before the call returns), so it is copied out at once, before the next call reuses it.
unsafe fn acb_start_impl(
    x: c_long,
    y: c_long,
    w: c_long,
    h: c_long,
    strict: bool,
    display_task: *mut c_long,
    playing_task: *mut c_long,
) -> c_int {
    if !display_task.is_null() {
        *display_task = 0;
    }
    if !playing_task.is_null() {
        *playing_task = 0;
    }
    let handle = current();
    if handle == 0 {
        return 0;
    }
    let Some(acb) = &fns().acb else { return 0 };
    let mut task: c_long = 0;
    let display = (acb.set_display_window)(handle, x, y, w, h, 1, &mut task);
    eventlog::log(&format!(
        "acb display fullscreen=1 rv={display} task={task}"
    ));
    if display == 1 && !display_task.is_null() {
        *display_task = task;
    }
    if strict && display != 1 {
        return 0;
    }
    let mut task2: c_long = 0;
    let playing = (acb.set_state)(handle, APPSTATE_FOREGROUND, PLAYSTATE_PLAYING, &mut task2);
    eventlog::log(&format!("acb playing rv={playing} task={task2}"));
    if playing == 1 && !playing_task.is_null() {
        *playing_task = task2;
    }
    (display == 1 && playing == 1) as c_int
}

pub unsafe fn acb_start(x: c_long, y: c_long, w: c_long, h: c_long) {
    let _ = acb_start_impl(
        x,
        y,
        w,
        h,
        false,
        std::ptr::null_mut(),
        std::ptr::null_mut(),
    );
}

/// The bind's two completions in one call: display at 1280x720 (strict — a refused display means
/// no bind), then PLAYING.
pub unsafe fn acb_finish(display_task: *mut c_long, playing_task: *mut c_long) -> c_int {
    acb_start_impl(0, 0, 1280, 720, true, display_task, playing_task)
}

pub unsafe fn acb_unload(task_out: *mut c_long) -> c_int {
    if !task_out.is_null() {
        *task_out = 0;
    }
    let h = current();
    if h == 0 {
        return 0;
    }
    let Some(acb) = &fns().acb else { return 0 };
    UNLOAD_TASK = 0;
    let rv = (acb.set_state)(
        h,
        APPSTATE_FOREGROUND,
        PLAYSTATE_UNLOADED,
        std::ptr::addr_of_mut!(UNLOAD_TASK) as *mut c_long,
    );
    let task = UNLOAD_TASK;
    eventlog::log(&format!("acb unloaded rv={rv} task={task}"));
    if rv == 1 && !task_out.is_null() {
        *task_out = task;
    }
    rv
}

/// Kodi-parity: mirror the ACB PLAYSTATE on transport pause/resume (the app owns the sink; the
/// pipeline Pause/Play alone leaves the ACB state stale). Only meaningful once the plane is bound.
pub unsafe fn acb_pause() {
    let h = current();
    if h == 0 {
        return;
    }
    if let Some(acb) = &fns().acb {
        let mut task: c_long = 0;
        let _ = (acb.set_state)(h, APPSTATE_FOREGROUND, PLAYSTATE_PAUSED, &mut task);
    }
}

pub unsafe fn acb_resume() {
    let h = current();
    if h == 0 {
        return;
    }
    if let Some(acb) = &fns().acb {
        let mut task: c_long = 0;
        let _ = (acb.set_state)(h, APPSTATE_FOREGROUND, PLAYSTATE_PLAYING, &mut task);
    }
}
