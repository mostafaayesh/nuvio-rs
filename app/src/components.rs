//! Shared layout components (docs/reimagine/COMPONENTS.md). First slice: the poster grid
//! geometry used by drawing, pointer hit-testing and focus movement so they cannot drift apart.

use nuvio_ui::{Painter, Rect};

pub const POSTER_W: f32 = 216.0;
pub const POSTER_H: f32 = 324.0;
pub const POSTER_RADIUS: f32 = 22.0;
pub const ROW_PITCH: f32 = 360.0;

#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GridDir {
    Left,
    Right,
    Up,
    Down,
}

/// A uniform poster grid. `x`/`y` are the top-left of row 0, column 0.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    pub x: f32,
    pub y: f32,
    pub cols: usize,
    pub width: f32,
    pub row_pitch: f32,
}

const CREAM: [f32; 4] = [1.0, 0.94, 0.86, 1.0];
const SAND: [f32; 4] = [0.80, 0.74, 0.66, 1.0];
const INK: [f32; 4] = [0.07, 0.055, 0.06, 1.0];

fn fire() -> [f32; 4] {
    crate::lamplight::fire()
}

/// Visual state shared by the reusable components.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    Focused,
    Kept,
    Rest,
}

/// One focus ring recipe: Fire when focused, cream when kept, none at rest.
pub fn focus_ring(p: Painter, rect: Rect, radius: f32, look: Look) {
    match look {
        Look::Focused => p.rring(rect, radius, 5.0, fire()),
        Look::Kept => p.rring(rect, radius, 5.0, CREAM),
        Look::Rest => {}
    }
}

/// How far outside the poster the focus ring's outer edge rests.
pub const RING_OUT: f32 = 8.0;

/// Poster ring for the grids: `fire()` where the remote is, cream when the focus is kept.
/// `out` is the distance of the 5 px stroke's outer edge from the artwork, so at [`RING_OUT`]
/// 3 px of page shows between them. Resting posters have no ring.
pub fn poster_ring(p: Painter, poster: Rect, fire_here: bool, out: f32) {
    let ring = Rect::new(
        poster.x - out,
        poster.y - out,
        poster.w + out * 2.0,
        poster.h + out * 2.0,
    );
    let color = if fire_here { fire() } else { CREAM };
    p.rring(ring, POSTER_RADIUS + out, 5.0, color);
}
/// Pure chip row layout: 48 high pills, 8 px apart, centred on `center_y`.
pub fn chip_rects(widths: &[f32], x: f32, center_y: f32) -> Vec<Rect> {
    let mut out = Vec::with_capacity(widths.len());
    let mut cx = x;
    for &w in widths {
        out.push(Rect::new(cx, center_y - 24.0, w, 48.0));
        cx += w + 8.0;
    }
    out
}

/// Chip: pill 48 high, 22 px horizontal padding, 26 bold label.
pub fn chip(p: Painter, r: Rect, label: &str, look: Look) {
    match look {
        Look::Focused => {
            p.rect(r, 24.0, fire(), fire(), 0.0);
        }
        Look::Kept => {
            p.rect(
                r,
                24.0,
                [1.0, 0.94, 0.86, 0.14],
                [1.0, 0.94, 0.86, 0.09],
                0.0,
            );
        }
        Look::Rest => {}
    }
    let color = if look == Look::Focused {
        INK
    } else if look == Look::Kept {
        CREAM
    } else {
        SAND
    };
    let face = crate::lamplight::FACE_BOLD;
    crate::lamplight::text_vcenter(p, label, r.x + 22.0, r.y + 24.0, 26, color, 0, face);
}

/// Centred dialog geometry: pane 720x260 with two 260 px buttons 24 px apart.
pub fn dialog_rects(safe_w: f32, act_w: f32) -> (Rect, Rect, Rect) {
    let w = 720.0;
    let h = 260.0;
    let x = (1920.0 - w) * 0.5;
    let y = (1080.0 - h) * 0.5;
    let gap = 24.0;
    let total = safe_w + gap + act_w;
    let bx = (1920.0 - total) * 0.5;
    let by = y + h - 88.0;
    (
        Rect::new(x, y, w, h),
        Rect::new(bx, by, safe_w, 64.0),
        Rect::new(bx + safe_w + gap, by, act_w, 64.0),
    )
}

/// Dim the screen and draw a glass dialog pane; buttons use [`dialog_rects`].
pub fn dialog_backdrop(p: Painter) -> (Rect, Rect, Rect) {
    p.rect(
        Rect::new(0.0, 0.0, 1920.0, 1080.0),
        0.0,
        [0.0, 0.0, 0.0, 0.65],
        [0.0, 0.0, 0.0, 0.65],
        0.0,
    );
    dialog_rects(260.0, 260.0)
}

/// Action button pill: 64 high, 28 bold, Focused Fire with INK label.
pub fn button(p: Painter, r: Rect, label: &str, look: Look) {
    match look {
        Look::Focused => {
            p.rect(r, 32.0, fire(), fire(), 0.0);
        }
        Look::Kept => {
            p.rect(
                r,
                32.0,
                [1.0, 0.94, 0.86, 0.18],
                [1.0, 0.94, 0.86, 0.12],
                0.0,
            );
        }
        Look::Rest => {
            p.rect(
                r,
                32.0,
                [1.0, 0.94, 0.86, 0.14],
                [1.0, 0.94, 0.86, 0.10],
                0.0,
            );
        }
    }
    let color = if look == Look::Focused { INK } else { CREAM };
    crate::lamplight::text_vcenter(p, label, r.x + r.w * 0.5, r.y + r.h * 0.5, 28, color, 1, 1);
}

/// Settings row: glass bar with ring focus (no full Fire fill).
pub struct SettingRow<'a> {
    pub name: &'a str,
    pub value: &'a str,
}

impl SettingRow<'_> {
    pub fn draw(&self, p: Painter, r: Rect, look: Look) {
        if look == Look::Focused {
            p.rect_rimmed_w(
                r,
                22.0,
                [1.0, 0.94, 0.86, 0.15],
                [1.0, 0.94, 0.86, 0.10],
                fire(),
                1.6,
                1.6,
            );
            focus_ring(p, r, 22.0, Look::Focused);
        } else {
            p.rect_rimmed_w(
                r,
                22.0,
                [1.0, 0.94, 0.86, 0.08],
                [1.0, 0.94, 0.86, 0.05],
                [1.0, 0.94, 0.86, 0.14],
                1.2,
                1.2,
            );
        }
        crate::lamplight::text_vcenter(p, self.name, r.x + 32.0, r.y + 36.0, 28, CREAM, 0, 1);
        if !self.value.is_empty() {
            crate::lamplight::text_vcenter(
                p,
                self.value,
                r.x + r.w - 32.0,
                r.y + 36.0,
                26,
                SAND,
                2,
                0,
            );
        }
    }
}

impl Grid {
    /// Movies, Series, Library: 7 columns filling 96..1824.
    pub const BROWSE: Grid = Grid {
        x: 96.0,
        y: 312.0,
        cols: 7,
        width: 1728.0,
        row_pitch: ROW_PITCH,
    };
    /// Search results: 4 columns on the right.
    pub const RESULTS: Grid = Grid {
        x: 852.0,
        y: 348.0,
        cols: 4,
        width: 972.0,
        row_pitch: ROW_PITCH,
    };
    /// Library: the same grid as Movies and Series.
    pub const LIBRARY: Grid = Grid {
        x: 96.0,
        y: 312.0,
        cols: 7,
        width: 1728.0,
        row_pitch: ROW_PITCH,
    };

    pub fn gap_x(self) -> f32 {
        if self.cols <= 1 {
            0.0
        } else {
            (self.width - self.cols as f32 * POSTER_W) / (self.cols as f32 - 1.0)
        }
    }

    pub fn pitch_x(self) -> f32 {
        POSTER_W + self.gap_x()
    }

    /// First visible row keeping `selected` inside the two full rows. A partial third row may
    /// show below them, so the last row always ends up in a full slot.
    pub fn start_row(self, selected: usize, len: usize) -> usize {
        let total_rows = len.div_ceil(self.cols);
        let mut start = (selected / self.cols).saturating_sub(1);
        if start + 2 > total_rows {
            start = total_rows.saturating_sub(2);
        }
        start
    }

    pub fn rect(self, index: usize, start_row: usize, scroll: f32) -> Rect {
        let row = index / self.cols;
        let col = index % self.cols;
        let row = row as i32 - start_row as i32;
        Rect::new(
            self.x + col as f32 * self.pitch_x(),
            self.y + row as f32 * self.row_pitch + scroll,
            POSTER_W,
            POSTER_H,
        )
    }

    /// Index under the pointer within the two full rows and the partial third from `start_row`.
    pub fn at(self, x: f32, y: f32, start_row: usize, len: usize) -> Option<usize> {
        if x < self.x || y < self.y || len == 0 {
            return None;
        }
        let col = ((x - self.x) / self.pitch_x()).floor() as usize;
        let row = ((y - self.y) / self.row_pitch).floor() as usize;
        if col >= self.cols || row > 2 {
            return None;
        }
        // Only count points inside the poster rectangle plus half-gap (nearest cell).
        let rect_col = self.x + col as f32 * self.pitch_x();
        if x > rect_col + POSTER_W + self.gap_x() * 0.5 {
            return None;
        }
        if y > self.y + row as f32 * self.row_pitch + POSTER_H + (self.row_pitch - POSTER_H) * 0.5 {
            return None;
        }
        let idx = (start_row + row) * self.cols + col;
        (idx < len).then_some(idx)
    }

    /// One focus move inside the grid. No wrap; a short last row clamps on Down.
    #[allow(dead_code)]
    pub fn step(self, at: usize, len: usize, dir: GridDir) -> Option<usize> {
        if len == 0 || at >= len {
            return None;
        }
        let col = at % self.cols;
        let next = match dir {
            GridDir::Left if col > 0 => at - 1,
            GridDir::Right if col + 1 < self.cols && at + 1 < len => at + 1,
            GridDir::Up if at >= self.cols => at - self.cols,
            GridDir::Down => {
                let down = at + self.cols;
                if down < len {
                    down
                } else {
                    let last = len - 1;
                    (last / self.cols > at / self.cols).then_some(last)?
                }
            }
            _ => return None,
        };
        Some(next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chip_rects_are_spaced_by_eight() {
        let r = chip_rects(&[100.0, 150.0, 120.0], 96.0, 310.0);
        assert_eq!(r.len(), 3);
        assert_eq!(r[0].y, 286.0);
        assert_eq!(r[1].x, 96.0 + 100.0 + 8.0);
        assert_eq!(r[2].x, 96.0 + 108.0 + 158.0);
    }

    #[test]
    fn dialog_buttons_do_not_touch() {
        let (pane, safe, act) = dialog_rects(260.0, 260.0);
        assert!(pane.x < safe.x && act.x + act.w < pane.x + pane.w);
        assert!(safe.x + safe.w + 8.0 <= act.x);
    }

    #[test]
    fn results_grid_uses_252_pitch_not_browse_gap() {
        let g = Grid::RESULTS;
        assert!((g.gap_x() - 36.0).abs() < 0.01);
        assert!((g.pitch_x() - 252.0).abs() < 0.01);
        assert_eq!(g.rect(1, 0, 0.0).x, 852.0 + 252.0);
    }

    #[test]
    fn library_grid_shares_the_browse_geometry() {
        let g = Grid::LIBRARY;
        assert_eq!(g.rect(7, 0, 0.0).y - g.rect(0, 0, 0.0).y, ROW_PITCH);
        assert_eq!(g.y, Grid::BROWSE.y);
    }

    #[test]
    fn browse_grid_starts_below_the_filter_row() {
        let g = Grid::BROWSE;
        assert_eq!(g.y, 312.0);
        let third_row_top = g.rect(g.cols * 2, 0, 0.0).y;
        assert_eq!(third_row_top, 312.0 + ROW_PITCH * 2.0);
        assert!(third_row_top < 1080.0);
    }

    #[test]
    fn browse_grid_fills_the_content_width() {
        let g = Grid::BROWSE;
        let last = g.rect(6, 0, 0.0);
        assert!((last.x + last.w - 1824.0).abs() < 0.01);
        assert!((g.gap_x() - 36.0).abs() < 0.01);
    }

    #[test]
    fn focus_always_lands_in_a_full_row() {
        let g = Grid::BROWSE;
        for len in 1..60 {
            for selected in 0..len {
                let start = g.start_row(selected, len);
                let r = g.rect(selected, start, 0.0);
                assert!(r.y >= g.y && r.y + r.h <= 1080.0, "{selected} of {len}");
            }
        }
    }

    #[test]
    fn pointer_round_trips_every_visible_cell() {
        for grid in [Grid::BROWSE, Grid::RESULTS, Grid::LIBRARY] {
            let len = grid.cols * 4 + 2;
            for selected in 0..len {
                let start = grid.start_row(selected, len);
                for offset in 0..grid.cols * 3 {
                    let idx = start * grid.cols + offset;
                    if idx >= len {
                        break;
                    }
                    let r = grid.rect(idx, start, 0.0);
                    assert_eq!(
                        grid.at(r.x + r.w * 0.5, r.y + r.h * 0.5, start, len),
                        Some(idx)
                    );
                }
            }
        }
    }

    #[test]
    fn step_stops_at_row_ends_and_short_last_row() {
        let g = Grid::BROWSE;
        assert_eq!(g.step(0, 10, GridDir::Left), None);
        assert_eq!(g.step(6, 10, GridDir::Right), None);
        assert_eq!(g.step(0, 10, GridDir::Up), None);
        assert_eq!(g.step(0, 9, GridDir::Down), Some(7));
        assert_eq!(g.step(6, 9, GridDir::Down), Some(8));
        assert_eq!(g.step(7, 9, GridDir::Down), None);
    }
}
