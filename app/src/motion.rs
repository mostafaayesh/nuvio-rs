//! Motion tokens from docs/BRAND-TRANSITIONS.md and docs/MOTION-PROPOSAL.md (v2).
//! Tokens/curves only: retargetable springs use `nuvio_ui::Spring` (which wraps
//! `nuvio_gfx::gfx::spring`); fixed one-shots use deterministic wrapping-millisecond glides.
//! Some tokens are reserved for transitions still to be wired (page/controls flight).
#![allow(dead_code)]

pub const LEAVE_MS: u32 = 90;
pub const STEP_MS: u32 = 160;
pub const PAGE_MS: u32 = 200;
pub const FLIGHT_MS: u32 = 240;
pub const DEVELOP_MS: u32 = 300;
pub const DIM_MS: u32 = 170;
pub const LAUNCH_MS: u32 = 360;
/// Launch splash (docs/SPLASH-REDESIGN.md): hold, leap, landing, valley opening, rest.
pub const SPLASH_STILL_MS: u32 = 80;
pub const SPLASH_LEAP_AT_MS: u32 = 200;
pub const SPLASH_LEAP_MS: u32 = 480;
pub const SPLASH_LAND_MS: u32 = SPLASH_LEAP_AT_MS + SPLASH_LEAP_MS;
pub const SPLASH_SETTLE_MS: u32 = 220;
pub const SPLASH_OPEN_MS: u32 = 420;
pub const SPLASH_OPEN_STEP_MS: u32 = 45;
pub const SPLASH_DAWN_MS: u32 = 360;
pub const SPLASH_END_MS: u32 = 1300;
pub const SPLASH_HOLD_LIMIT_MS: u32 = 1500;
/// Splash exit: the picture freezes and the light gathers into the lamp (dark), the lamp flies
/// to the Home card (LAUNCH_MS), Home fades up over `SPLASH_EXIT_HOME_MS`, done at `SPLASH_EXIT_MS`.
pub const SPLASH_EXIT_DARK_MS: u32 = 160;
pub const SPLASH_EXIT_HOME_MS: u32 = 300;
pub const SPLASH_EXIT_MS: u32 = SPLASH_EXIT_DARK_MS + SPLASH_EXIT_HOME_MS;
/// Reduced motion: hold the first frame, fade to black for this long, then Home fades up the same.
pub const SPLASH_REDUCED_MS: u32 = 80;
pub const RISE: f32 = 28.0;

/// Largest delta handed to integrators/animations after a stall (matches nuvio_machine::motion).
pub const FRAME_DT_US: u32 = 50_000;
/// Reduced-motion page entrance: short opacity fade only.
pub const REDUCED_PAGE_MS: u32 = 80;
/// Returning (back) is a shorter opacity-only fade.
pub const BACK_PAGE_MS: u32 = 140;
/// Detail source-list entrance: fade + small upward glide; closes instantly.
pub const SOURCE_LIST_MS: u32 = 120;
pub const SOURCE_LIST_REDUCED_MS: u32 = 100;
/// Detail bookmark save pop and button press feedback.
pub const BOOKMARK_POP_MS: u32 = 220;
pub const PRESS_MS: u32 = 180;
pub const PRESS_DOWN_MS: u32 = 60;
/// Pointer click confirmation ring (single SDF ring; never a cursor trail).
pub const CLICK_RING_MS: u32 = 120;
/// Settling margin after a page transition so the fully opaque final frame is always drawn.
pub const PAGE_SETTLE_MS: u32 = PAGE_MS + 32;

/// Spring parameters for the shared `nuvio_ui::Spring` helpers (mass = 1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpringSpec {
    pub k: f32,
    pub zeta: f32,
}

/// Home resting-poster strip: ±252 px to zero, near-critical, ~200 ms.
pub const STRIP: SpringSpec = SpringSpec {
    k: 1100.0,
    zeta: 0.92,
};
/// Micro button/key press rebound; the only intentionally underdamped token (≤4% overshoot).
pub const PRESS: SpringSpec = SpringSpec {
    k: 600.0,
    zeta: 0.72,
};
/// Bookmark save pop; same restrained bounce family as PRESS (≤5%).
pub const POP: SpringSpec = SpringSpec {
    k: 650.0,
    zeta: 0.72,
};
/// M4: grid row scroll and gliding nav/season pills (critically damped, no overshoot).
pub const GRID: SpringSpec = SpringSpec {
    k: 1300.0,
    zeta: 0.96,
};
pub const PILL: SpringSpec = SpringSpec {
    k: 1500.0,
    zeta: 0.92,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MotionMode {
    #[default]
    Full,
    Reduced,
}

impl MotionMode {
    pub fn reduced(self) -> bool {
        matches!(self, Self::Reduced)
    }
}

/// Spatial spring parameters, or `None` in reduced motion (callers snap with `jump`).
pub fn spatial(spec: SpringSpec, mode: MotionMode) -> Option<(f32, f32)> {
    (!mode.reduced()).then_some((spec.k, spec.zeta))
}

/// Deterministic one-shot progress for a transition that started at `start_ms`; wrapping u32 ms.
pub fn glide(now: u32, start: u32, duration_ms: u32) -> f32 {
    if duration_ms == 0 {
        return 1.0;
    }
    out_cubic(now.wrapping_sub(start) as f32 / duration_ms as f32)
}

/// Frame delta in microseconds from wrapping millisecond timestamps, clamped against stalls.
pub fn frame_dt_us(now_ms: u32, last_ms: u32) -> u32 {
    now_ms.saturating_sub(last_ms).min(FRAME_DT_US / 1000) * 1000
}

/// Page entrance duration: `Reduced` is a short fade with no rise.
pub fn page_entrance_ms(mode: MotionMode) -> u32 {
    if mode.reduced() {
        REDUCED_PAGE_MS
    } else {
        PAGE_MS
    }
}

/// Page entrance rise in pixels (zero in reduced motion).
pub fn page_rise_px(mode: MotionMode) -> f32 {
    if mode.reduced() {
        0.0
    } else {
        RISE * 0.4
    }
}

pub fn out_cubic(t: f32) -> f32 {
    let u = 1.0 - t.clamp(0.0, 1.0);
    1.0 - u * u * u
}

pub fn in_out_cubic(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 {
        4.0 * t * t * t
    } else {
        1.0 - (2.0 - 2.0 * t).powi(3) / 2.0
    }
}

/// Out-cubic progress of a transition that started `elapsed` ms ago over `duration` ms.
pub fn progress(elapsed: u32, duration: u32) -> f32 {
    if duration == 0 {
        return 1.0;
    }
    out_cubic(elapsed as f32 / duration as f32)
}

/// Smoothstep used by the existing backdrop/lamp visuals.
pub fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glide_is_clamped_and_reaches_one_at_the_end() {
        assert_eq!(glide(100, 100, 200), 0.0);
        assert_eq!(glide(300, 100, 200), 1.0);
        assert_eq!(glide(500, 100, 200), 1.0);
        assert_eq!(glide(100, 100, 0), 1.0);
    }

    #[test]
    fn frame_dt_is_clamped_against_long_stalls() {
        assert_eq!(frame_dt_us(16, 0), 16_000);
        assert_eq!(frame_dt_us(1_000_000, 0), FRAME_DT_US);
        assert_eq!(frame_dt_us(0, 100), 0);
    }

    #[test]
    fn reduced_motion_disables_spatial_springs_and_page_rise() {
        assert!(spatial(STRIP, MotionMode::Full).is_some());
        assert_eq!(spatial(STRIP, MotionMode::Reduced), None);
        assert_eq!(page_rise_px(MotionMode::Reduced), 0.0);
        assert_eq!(page_entrance_ms(MotionMode::Reduced), REDUCED_PAGE_MS);
        assert!(page_entrance_ms(MotionMode::Full) > REDUCED_PAGE_MS);
    }
}
