//! The webOS platform's service table and constants — the slimmed successor of the vendored
//! crate's `port.rs`.
//!
//! The Plex-facing half stayed behind in `engine/`: the `PLATFORM` composition (the host-facade
//! `Shell`/`FrameProbe` impls over [`system`]), the C entries (`plex_run`, `plx_launch_args`) and
//! the `hosted-entry` run hook. Nuvio's own entry and window composition land with the app crate;
//! what the platform states for the lower layers is [`SERVICES`] — the `nuvio_os::tv::Services`
//! table — plus the install directory and the interface-resolution helpers the window plan will
//! ask for.

use std::os::raw::c_int;

#[cfg(all(not(test), feature = "feed-sink"))]
const SINK: &dyn nuvio_os::tv::sink::VideoSink = &crate::webos::video_sink::StarfishSink;
#[cfg(any(test, not(feature = "feed-sink")))]
const SINK: &dyn nuvio_os::tv::sink::VideoSink = &nuvio_os::tv::sink::NoSink;

// URI-only native builds retain the display vtable without the packet-feed vtable.
#[cfg(not(test))]
const DISPLAY: &dyn nuvio_os::tv::sink::DisplaySink = &crate::webos::video_sink::StarfishSink;
#[cfg(test)]
const DISPLAY: &dyn nuvio_os::tv::sink::DisplaySink = SINK;

/// The Developer Mode install directory of the Nuvio app: the payload's last resort when
/// `/proc/self/exe` cannot be read (not expected on a device), which the table's `layout` states.
///
/// The Developer Mode install directory of the Nuvio app. Decided 2026-12-19: a new id,
/// `space.nuviors.webos` — the native app installs alongside the JS app (which keeps
/// `space.nuvio.webos`) rather than replacing it.
pub const INSTALL_DIR: &str = "/media/developer/apps/usr/palm/applications/space.nuviors.webos";

/// What the lower layers read: the webOS identity, key manager, Home key and toast, the storage
/// helper and the native playback seam. The window, the bus pump and the frame probe are the app
/// loop's own, composed over [`crate::system`] when the app crate lands.
pub static SERVICES: nuvio_os::tv::Services = nuvio_os::tv::Services {
    identity: nuvio_os::tv::IdentityHooks {
        probe_device: crate::webos::probe,
        start_capability_probe: crate::webos::caps::start_probe,
        repair_native_video: Some(crate::webos::jail_repair::execute),
        packet_probe: None,
        device_files: crate::webos::DEVICE_FILES,
        system_locale: crate::webos::system_locale,
        sound_output: crate::webos::sound_output,
        device_id: crate::webos::device_id,
    },
    secure: nuvio_os::tv::SecureHooks {
        seal: crate::keymanager::seal,
        open: crate::keymanager::open,
        remove: crate::keymanager::remove,
        mode: nuvio_os::tv::secure::StoreMode::Durable,
    },
    system: nuvio_os::tv::SystemHooks {
        go_home: crate::webos::go_home,
        poll_home: crate::webos::poll_home,
        deliver_toast: crate::webos::toast::deliver,
        open_updater: crate::webos::updater::open,
    },
    storage: nuvio_os::tv::StorageHooks {
        authority: nuvio_os::tv::authority::Authority::Helper,
    },
    // The derivation, with the one thing only webOS knows: the Developer Mode install directory, the
    // payload's last resort when `/proc/self/exe` cannot be read (not expected on a device).
    layout: nuvio_os::tv::Layout {
        payload_dir: nuvio_os::tv::Layout::DERIVED.payload_dir,
        state_root: nuvio_os::tv::Layout::DERIVED.state_root,
        fallback_dir: INSTALL_DIR,
    },
    // What this television's firmwares answer to, in the order worth trying (releases 5.3.1 and
    // 6.4.0 keep a `libcurl.so.5` alias beside the real `.so.4`); EGL is LG's `libEGLfk.so.2`
    // where a set carries it (webOS 2.2.3-5.3.1), else `libEGL.so.1`.
    libraries: nuvio_os::tv::Libraries {
        curl: &["libcurl.so.4", "libcurl.so.5"],
        egl: &["libEGLfk.so.2", "libEGL.so.1", "libEGL.so"],
    },
    #[cfg(all(target_arch = "arm", target_os = "linux"))]
    crash_capture: crate::crash_capture::HOOKS,
    #[cfg(not(all(target_arch = "arm", target_os = "linux")))]
    crash_capture: nuvio_os::tv::crash_capture::Hooks::NONE,
    legacy_webos_media: nuvio_os::tv::LegacyWebosMedia {
        sink: SINK,
        display_sink: DISPLAY,
        uri_media: crate::webos::URI_MEDIA,
    },
};

/// The canvas the interface is authored at, which is the window a webOS 4+ set always gets.
pub const CANVAS: (c_int, c_int) = (
    nuvio_base::surface::LOGICAL_W as c_int,
    nuvio_base::surface::LOGICAL_H as c_int,
);

/// The window to ask for when it is not the 1920x1080 canvas, `None` for the canvas (1:1):
/// whatever `/tmp/plxnative-drawable=<W>x<H>` says when that trigger is armed (dev builds only;
/// it outranks the setting and is bounded so a typo cannot ask for nonsense), else, on webOS 1-3
/// only, the install-wide Settings > System > Interface resolution choice. **Automatic is the
/// canvas on every set**, and webOS 4+ is always the canvas.
///
/// What was measured upstream (heartbeat framedrop A/B, not `profile-tv` counters): on a 2016
/// 55UH650V (webOS 3.4.3, Mali-T760) at 1280x720, average 46.9 -> 54.5 fps and frames over 33 ms
/// from 7.1% to 0.5%; on a 2017 OLED C7V (webOS 3.9.3, Mali-T820) frames over 16.7 ms from 36% at
/// 1080p to 2% at 1280x720. `surface::probe` reads back what webOS granted and `scale`/`viewport`
/// fit the canvas into it.
pub fn requested_drawable(stored: Option<(c_int, c_int)>) -> Option<(c_int, c_int)> {
    if let Some(v) = nuvio_base::devtrig::read("drawable") {
        let parsed = v.trim().split_once('x').and_then(|(w, h)| {
            Some((
                w.trim().parse::<c_int>().ok()?,
                h.trim().parse::<c_int>().ok()?,
            ))
        });
        let ok =
            parsed.filter(|&(w, h)| (640..=CANVAS.0).contains(&w) && (360..=CANVAS.1).contains(&h));
        nuvio_base::eventlog::log(&format!(
            "surface: drawable trigger {:?} -> {:?}",
            v.trim(),
            ok
        ));
        if ok.is_some() {
            return ok;
        }
    }
    let major = nuvio_os::tv::device::info().major;
    let size = drawable_for_setting(major, stored);
    nuvio_base::eventlog::log(&format!(
        "surface: webOS major {major}, Interface resolution {stored:?} -> {size:?}"
    ));
    size
}

/// The window an Interface resolution choice asks for on firmware `major`: `stored` where the
/// setting is offered (webOS 1-3), and `None` on every set it is not offered on (webOS 4+ or
/// unknown) whatever is stored, so a record carried over from another set cannot shrink the
/// interface where the owner has no way to change it back.
pub fn drawable_for_setting(major: u32, stored: Option<(c_int, c_int)>) -> Option<(c_int, c_int)> {
    if nuvio_os::tv::device::offers_ui_resolution(major) {
        stored
    } else {
        None
    }
}

/// Where to retry when the set refuses a window of size `asked`: the native canvas, unless that
/// is what was asked, which has nowhere left to fall back to.
pub fn window_fallback(asked: (c_int, c_int)) -> Option<(c_int, c_int)> {
    (asked != CANVAS).then_some(CANVAS)
}

#[cfg(test)]
mod tests {
    use super::{drawable_for_setting, window_fallback, CANVAS, SERVICES};

    /// Automatic is the native canvas on every set and asks for no smaller window. The other
    /// options ask for exactly their size.
    #[test]
    fn the_setting_maps_to_the_requested_window() {
        for major in [1, 2, 3] {
            assert_eq!(drawable_for_setting(major, None), None);
            assert_eq!(
                drawable_for_setting(major, Some((1600, 900))),
                Some((1600, 900))
            );
            assert_eq!(
                drawable_for_setting(major, Some((960, 540))),
                Some((960, 540))
            );
        }
        assert_eq!(
            drawable_for_setting(3, Some((1280, 720))),
            Some((1280, 720))
        );
        // webOS 4+, or a set that never said, keeps the canvas whatever a record carried over holds
        for major in [0, 4, 5, 6, 22] {
            for stored in [None, Some((1600, 900)), Some((960, 540))] {
                assert_eq!(
                    drawable_for_setting(major, stored),
                    None,
                    "major {major} {stored:?}"
                );
            }
        }
    }

    /// A persisted size the set will not give must never brick launch: a refused smaller window is
    /// retried ONCE at the native canvas, and a refused native window has nowhere left to fall.
    #[test]
    fn a_refused_smaller_window_retries_once_at_the_native_canvas() {
        assert_eq!(window_fallback((1600, 900)), Some(CANVAS));
        assert_eq!(window_fallback((960, 540)), Some(CANVAS));
        assert_eq!(
            window_fallback(CANVAS),
            None,
            "the native canvas has no fallback"
        );
    }

    /// **The webOS table states the storage helper as the authority**: on a television that is
    /// DB8, and a table that stated `Files` would say the app's own files are.
    #[test]
    fn the_webos_table_states_the_storage_helper_as_the_authority() {
        assert_eq!(
            SERVICES.storage.authority,
            nuvio_os::tv::authority::Authority::Helper
        );
        assert_eq!(
            SERVICES.secure.mode,
            nuvio_os::tv::secure::StoreMode::Durable
        );
    }

    /// **The webOS library names and install fallback, pinned element for element.** The lists are
    /// what the three libcurl tables and the EGL probe carried as literals before the platform
    /// stated them, minus the macOS dylib that can never open on a television; the ORDER is part
    /// of the pin (`.so.4` before `.so.5`, LG's `libEGLfk.so.2` before the Mesa-style
    /// `libEGL.so.1`). The last resort is the shipped Developer Mode install directory.
    ///
    /// The `paths` migration-source pin (upstream: the session candidates carry the install
    /// directory's `auth.json`) waits for the app-id decision — `nuvio_base::paths` still spells the
    /// vendored engine's directories.
    #[test]
    fn the_webos_table_states_its_library_names_and_its_install_fallback() {
        assert_eq!(SERVICES.libraries.curl, ["libcurl.so.4", "libcurl.so.5"]);
        assert_eq!(
            SERVICES.libraries.egl,
            ["libEGLfk.so.2", "libEGL.so.1", "libEGL.so"]
        );
        assert_eq!(
            SERVICES.layout.fallback_dir,
            "/media/developer/apps/usr/palm/applications/space.nuviors.webos"
        );
        assert_ne!(
            SERVICES.libraries,
            nuvio_os::tv::Libraries::NONE,
            "a television has libcurl and EGL"
        );
    }
}
