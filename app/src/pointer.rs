//! Magic Remote pointer state shared by the Wayland loop and the drawn UI.
//!
//! The loop turns `wl_pointer` events into a small cursor snapshot plus logical pointer events;
//! screens consume those in their Tick step and draw the cursor at the end of their frame.
//! See docs/MAGIC-POINTER.md.

// The simulator feeds this from the mouse and never calls `leave`.
#![cfg_attr(not(feature = "wayland"), allow(dead_code))]

use nuvio_ui::{Painter, Rect};
use std::sync::Mutex;

#[derive(Clone, Copy, Debug, Default)]
pub struct Cursor {
    pub x: f32,
    pub y: f32,
    pub visible: bool,
}

#[derive(Clone, Copy, Debug)]
pub enum PointerEvent {
    Motion { x: f32, y: f32 },
    Click { x: f32, y: f32 },
    Scroll { x: f32, y: f32, delta: f32 },
}

static CURSOR: Mutex<Cursor> = Mutex::new(Cursor {
    x: 960.0,
    y: 540.0,
    visible: false,
});

static EVENTS: Mutex<Vec<PointerEvent>> = Mutex::new(Vec::new());

pub fn cursor() -> Cursor {
    *CURSOR.lock().unwrap_or_else(|p| p.into_inner())
}

pub fn move_cursor(x: f32, y: f32) {
    let mut c = CURSOR.lock().unwrap_or_else(|p| p.into_inner());
    c.x = x.clamp(0.0, 1920.0);
    c.y = y.clamp(0.0, 1080.0);
    c.visible = true;
    drop(c);
    events().push(PointerEvent::Motion { x, y });
}

pub fn click(x: f32, y: f32) {
    let x = x.clamp(0.0, 1920.0);
    let y = y.clamp(0.0, 1080.0);
    {
        let mut c = CURSOR.lock().unwrap_or_else(|p| p.into_inner());
        c.x = x;
        c.y = y;
        c.visible = true;
    }
    if !crate::prefs::motion_mode().reduced() {
        *CLICK_RING.lock().unwrap_or_else(|p| p.into_inner()) =
            Some((x, y, std::time::Instant::now()));
    }
    events().push(PointerEvent::Click { x, y });
}

pub fn scroll(x: f32, y: f32, delta: f32) {
    events().push(PointerEvent::Scroll { x, y, delta });
}

pub fn hide_cursor() {
    let mut c = CURSOR.lock().unwrap_or_else(|p| p.into_inner());
    c.visible = false;
}

pub fn leave() {
    let mut c = CURSOR.lock().unwrap_or_else(|p| p.into_inner());
    c.visible = false;
}

fn events() -> std::sync::MutexGuard<'static, Vec<PointerEvent>> {
    EVENTS.lock().unwrap_or_else(|p| p.into_inner())
}

static CLICK_RING: Mutex<Option<(f32, f32, std::time::Instant)>> = Mutex::new(None);

/// True while the click ring needs redraw ticks.
pub fn animating() -> bool {
    CLICK_RING
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .is_some()
}

pub fn take_events() -> Vec<PointerEvent> {
    std::mem::take(&mut *events())
}

/// A 28 px Lamplight lamp cursor: dark halo, cream ring, Fire dot, plus the short click ring.
pub fn draw_cursor(p: Painter) {
    let c = cursor();
    // Copied out first: a guard in the `if let` would still be held when the ring is cleared below.
    let click = *CLICK_RING.lock().unwrap_or_else(|p| p.into_inner());
    if let Some((x, y, started)) = click {
        let elapsed = started.elapsed().as_millis() as u32;
        if elapsed >= crate::motion::CLICK_RING_MS {
            *CLICK_RING.lock().unwrap_or_else(|p| p.into_inner()) = None;
        } else {
            let t = elapsed as f32 / crate::motion::CLICK_RING_MS as f32;
            let radius = 14.0 + 24.0 * crate::motion::out_cubic(t);
            let thickness = 3.2 * (1.0 - t * 0.6);
            let ring = Rect::new(x - radius, y - radius, radius * 2.0, radius * 2.0);
            p.rring(ring, radius, thickness, [1.0, 0.667, 0.298, 1.0 - t]);
        }
    }
    if !c.visible {
        return;
    }
    p.rect(
        Rect::new(c.x - 17.0, c.y - 17.0, 34.0, 34.0),
        17.0,
        [0.0, 0.0, 0.0, 0.55],
        [0.0, 0.0, 0.0, 0.55],
        0.0,
    );
    p.rect(
        Rect::new(c.x - 13.0, c.y - 13.0, 26.0, 26.0),
        13.0,
        [1.0, 0.953, 0.886, 0.96],
        [1.0, 0.953, 0.886, 0.96],
        0.0,
    );
    p.rect(
        Rect::new(c.x - 5.0, c.y - 5.0, 10.0, 10.0),
        5.0,
        [1.0, 0.667, 0.298, 1.0],
        [1.0, 0.667, 0.298, 1.0],
        0.0,
    );
}
