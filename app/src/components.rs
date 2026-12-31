#![allow(dead_code)] // component kit grows by adoption (COMPONENTS.md order)

//! Shared layout components (docs/reimagine/COMPONENTS.md). First slice: the poster grid
//! geometry used by drawing, pointer hit-testing and focus movement so they cannot drift apart.

use nuvio_ui::Rect;

pub const POSTER_W: f32 = 216.0;
pub const POSTER_H: f32 = 324.0;
pub const POSTER_RADIUS: f32 = 22.0;
pub const ROW_PITCH: f32 = 360.0;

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
    pub row_pitch: f32,
}

/// One focus ring recipe for poster grids: Fire for the focused card, cream for kept focus,
/// faint rim at rest.
pub fn poster_ring(
    p: nuvio_ui::Painter,
    rect: Rect,
    focused: bool,
    fire_here: bool,
    width: f32,
    radius: f32,
) {
    const CREAM: [f32; 4] = [1.0, 0.94, 0.86, 1.0];
    if focused && fire_here {
        p.rring(rect, radius, width, [0.95, 0.42, 0.18, 1.0]);
    } else if focused {
        p.rring(rect, radius, 3.0, CREAM);
    } else {
        p.rring(rect, radius, 1.4, [1.0, 0.94, 0.86, 0.12]);
    }
}

impl Grid {
    /// Movies, Series, Library: 7 columns filling 96..1824.
    pub const BROWSE: Grid = Grid {
        x: 96.0,
        y: 348.0,
        cols: 7,
        row_pitch: ROW_PITCH,
    };
    /// Search results: 4 columns on the right.
    pub const RESULTS: Grid = Grid {
        x: 852.0,
        y: 348.0,
        cols: 4,
        row_pitch: ROW_PITCH,
    };
    /// Library: 7 columns on a taller 406 px row pitch (room for progress marks).
    pub const LIBRARY: Grid = Grid {
        x: 96.0,
        y: 232.0,
        cols: 7,
        row_pitch: 406.0,
    };

    pub fn gap_x(self) -> f32 {
        if self.cols <= 1 {
            0.0
        } else {
            let content = 1728.0;
            (content - self.cols as f32 * POSTER_W) / (self.cols as f32 - 1.0)
        }
    }

    pub fn pitch_x(self) -> f32 {
        POSTER_W + self.gap_x()
    }

    /// First visible row for a two-row window keeping `selected` in view.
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

    /// Index under the pointer within the two visible rows starting at `start_row`.
    pub fn at(self, x: f32, y: f32, start_row: usize, len: usize) -> Option<usize> {
        if x < self.x || y < self.y || len == 0 {
            return None;
        }
        let col = ((x - self.x) / self.pitch_x()).floor() as usize;
        let row = ((y - self.y) / self.row_pitch).floor() as usize;
        if col >= self.cols || row > 1 {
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
    fn library_grid_keeps_its_taller_row() {
        let g = Grid::LIBRARY;
        assert_eq!(g.rect(7, 0, 0.0).y - g.rect(0, 0, 0.0).y, 406.0);
    }

    #[test]
    fn browse_grid_fills_the_content_width() {
        let g = Grid::BROWSE;
        let last = g.rect(6, 0, 0.0);
        assert!((last.x + last.w - 1824.0).abs() < 0.01);
        assert!((g.gap_x() - 36.0).abs() < 0.01);
    }

    #[test]
    fn pointer_round_trips_every_visible_cell() {
        for grid in [Grid::BROWSE, Grid::RESULTS, Grid::LIBRARY] {
            let len = grid.cols * 4 + 2;
            for selected in 0..len {
                let start = grid.start_row(selected, len);
                for offset in 0..grid.cols * 2 {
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
