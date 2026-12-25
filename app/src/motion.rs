// Motion tokens from docs/BRAND-TRANSITIONS.md: one lamp, one rhythm.
// Some tokens are reserved for transitions still to be wired (page/controls flight).
#![allow(dead_code)]

pub const LEAVE_MS: u32 = 90;
pub const STEP_MS: u32 = 160;
pub const PAGE_MS: u32 = 200;
pub const FLIGHT_MS: u32 = 240;
pub const DEVELOP_MS: u32 = 300;
pub const DIM_MS: u32 = 170;
pub const LAUNCH_MS: u32 = 360;
pub const RISE: f32 = 28.0;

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
