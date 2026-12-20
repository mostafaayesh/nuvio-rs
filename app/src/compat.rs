//! Build-time compatibility shims for the target's libc.
//!
//! The webosbrew native-toolchain NDK ships glibc 2.12, which predates `getauxval` (added in
//! glibc 2.16). Rust std's stack-overflow handler calls it unconditionally on Linux —
//! `sigstack_size` reads `AT_MINSIGSTKSZ` — so on this target the symbol would be left undefined
//! at link time. This module supplies a bounded fallback: read `/proc/self/auxv` once and look the
//! key up.
//!
//! It is a faithful port of the engine's `compat/getauxval.c`, reduced to what std actually needs:
//! std computes `SIGSTKSZ.max(value)` and treats a return of 0 as "not found" (its own comment:
//! "If getauxval couldn't find the entry, it returns 0"), ignoring errno — so no errno contract is
//! required here. A read failure likewise yields 0, and std falls back to the `SIGSTKSZ` constant,
//! which is the correct answer on a kernel that does not advertise a dynamic signal stack size.
//!
//! Compiled for ARM32 Linux only — the one target here whose libc lacks the symbol. Every other
//! target's libc provides `getauxval`, and this module is inert there.

#[cfg(all(target_arch = "arm", target_os = "linux"))]
mod getauxval_compat {
    use std::os::raw::c_ulong;
    use std::sync::OnceLock;

    /// Cached `/proc/self/auxv` entries: `(key, value)` pairs in order, stopping at `AT_NULL`.
    static AUXV: OnceLock<Vec<(c_ulong, c_ulong)>> = OnceLock::new();

    /// One `unsigned long` at `offset` in a pair. The auxv is the target's native layout;
    /// armv7-unknown-linux-gnueabi is little-endian.
    fn ulong_at(bytes: &[u8], offset: usize) -> c_ulong {
        let width = std::mem::size_of::<c_ulong>();
        let mut buf = [0u8; std::mem::size_of::<c_ulong>()];
        buf.copy_from_slice(&bytes[offset..offset + width]);
        c_ulong::from_ne_bytes(buf)
    }

    fn read_auxv() -> Vec<(c_ulong, c_ulong)> {
        let Ok(data) = std::fs::read("/proc/self/auxv") else {
            return Vec::new();
        };
        let pair = std::mem::size_of::<c_ulong>() * 2;
        let mut out = Vec::new();
        for chunk in data.chunks_exact(pair) {
            let key = ulong_at(chunk, 0);
            if key == 0 {
                break; // AT_NULL terminates the vector.
            }
            out.push((key, ulong_at(chunk, std::mem::size_of::<c_ulong>())));
        }
        out
    }

    /// `getauxval` — the glibc 2.12 fallback. Returns the auxiliary-vector value for `key`, or 0
    /// when the entry is absent, which is how std detects "this kernel does not provide it".
    #[no_mangle]
    pub extern "C" fn getauxval(key: c_ulong) -> c_ulong {
        AUXV
            .get_or_init(read_auxv)
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, v)| *v)
            .unwrap_or(0)
    }
}