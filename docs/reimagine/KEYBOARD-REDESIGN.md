# Search keyboard: review and redesign

31 December 2026. Line numbers refer to commit `e4d00d1`. Coordinates are in the 1920 x 1080 canvas.

Checked in the WSLg simulator at native size with the arrow keys, OK and Back. Pointer findings come from the code: the
simulator has no pointer input (`pointer.rs:7`). Nothing here was checked on the TV.

| Mockup | Shows |
|---|---|
| `mockups/keyboard-redesign.png` | Typing: Fire on the key, cream ring on the first result |
| `mockups/keyboard-redesign-results.png` | Remote in the results: Fire ring there, cream on the key you left |
| `mockups/keyboard-redesign-states.png` | The four key states and how focus moves |
| `mockups/keyboard-redesign-before-after.png` | Today's pane and the new one, insets marked |

Rebuild with `python docs/reimagine/mockups/make_keyboard_mockups.py`. It fails if the four insets stop being equal.

## 1. Diagnosis

The 6 x 6 grid with three double-width keys (`e4d00d1`) fixed the lopsided last row. What still looks or feels wrong:

### Alignment

| # | Now | Why it looks off |
|---|---|---|
| A1 | Pane insets: left 28, right 27, top 20, bottom 42 | The keys sit high in the pane, with a band of empty glass under Space |
| A2 | Gaps: 13 across, 16 down | Rows drift apart; the grid reads as stripes |
| A3 | Key grid is 665 wide, query field 664 | Right edges miss by 1 px |
| A4 | Pane ends at 1010, posters at 1024 | Two nearly equal bottom edges side by side |
| A5 | Results start at x 840, 24 px from the pane | Off the page grid (852). The last poster ends at 1812, not 1824 |
| A6 | Posters start at y 340 | Movies and Series start at 348 |
| A7 | Hint at y 1028 | Drawn across the bottom edge of the second row of posters |

### Look

| # | Now | Why it matters |
|---|---|---|
| L1 | All 39 keys, the field and the pane have an outline | 41 outlines compete with the one thing that should stand out |
| L2 | `glass()` tints the pane with the result's artwork colour | The keyboard turns green, blue or brown as results change. The spec says it is never tinted |
| L3 | Letters 34, words 25, both SAND | Smaller and dimmer than the mockup's 36 and 28 in CREAM. 25 is not a type token |
| L4 | "Del" beside "Space" and "Clear" | An abbreviation with room for the full word |
| L5 | Fire caret | Fire means focus. The caret is never focused |
| L6 | "Search movies and series" in the field and again at the right | Same words twice, with half the screen empty |

### Focus (all reproduced in the simulator unless noted)

| # | What happens | Cause |
|---|---|---|
| F1 | Right on Space does nothing | `screen.rs:1681` looks up `col + 1`, which is still Space |
| F2 | Right from F, L, R, X, 3, 9 or Clear does nothing | Nothing connects the last column to the results |
| F3 | With results, Up from row 1 goes to the results, not the bar | `screen.rs:1413-1423`, left from the old layout |
| F4 | Up from G, H, I or J jumps to the bar, skipping row 1 | `screen.rs:1144` tests `elem < 10`; rows are 6 wide now |
| F5 | Down in the results leaves them, even from the top row | `screen.rs:1364`. The second row is reachable only by pressing Right four times |
| F6 | Left on the first result does nothing | `screen.rs:1341` |
| F7 | Results 9 and up can be selected but are never drawn | `lamplight.rs:4966` takes 8. The title changes and no ring is visible |
| F8 | After opening a result and coming back, Back lands on A | The key you left is not stored |
| F9 | Pointing at or clicking a key does nothing (code only) | `handle_pointer` has no Search case (`screen.rs:670`) |
| F10 | A failed search hides results that are still loaded (code only) | `lamplight.rs:4896-4902` returns early |

**F1 to F7 matter more than the alignment.** They make the page feel broken with a remote.

## 2. What good TV keyboards do

| Practice | Source | Here |
|---|---|---|
| Buttons at least 75 x 75 px at 1080p | [LG webOS UX checklist](https://webostv.developer.lge.com/design/overview/ux-checklist) | Keys are 100 x 92 |
| Every item reachable by arrows, OK and the cursor | Same | Fixes F1 to F7 and F9 |
| A grid, with movement in the direction pressed | [Samsung design principles](https://developer.samsung.com/smarttv/design/design-principles.html) | Right from the last key goes right, into the results |
| 5% margins; no thin type | [Android TV style](https://developer.android.com/design/tv/style.html) | Pane starts at x 96, ends at y 1032. Labels are bold |
| Focus changes at least a 2 px perimeter, at 3:1 or more | [WCAG 2.2, 2.4.13](https://www.w3.org/WAI/WCAG22/Understanding/focus-appearance.html) | The whole key fills. Fire against the pane is 8.2:1 |
| A roughly square layout keeps keys close together | [Dual-Cursor study, citing earlier work](https://academic.oup.com/iwc/article/31/3/263/5556114) | 6 x 6 |

**A fair objection:** the same study cites tests where newcomers typed faster on QWERTY than on alphabetical layouts. A 10-wide QWERTY
would not fit beside the results at this key size, and seeing results while typing is the point of the page. A to Z stays.

## 3. The new layout

One rule: **30 px inside the pane on all four sides, 12 px between keys in both directions.**

| Part | x | y | w | h | Corner |
|---|---:|---:|---:|---:|---:|
| Pane | 96 | 140 | 720 | 892 | 28 |
| Query field | 126 | 170 | 660 | 84 | 20 |
| Letter and number keys | 126 | 286 | 100 | 92 | 20 |
| Space, Delete, Clear | 126, 350, 574 | 910 | 212 | 92 | 20 |

- Columns start at 126, 238, 350, 462, 574, 686 (pitch 112).
- Rows start at 286, 390, 494, 598, 702, 806, 910 (pitch 104).
- Field and keys share both edges: 126 and 786. The pane ends at 1032, with the second row of posters.

```
A  B  C  D  E  F
G  H  I  J  K  L
M  N  O  P  Q  R
S  T  U  V  W  X
Y  Z  0  1  2  3
4  5  6  7  8  9
Space Delete Clear     each exactly two keys and one gap wide
```

### Text

| Text | Size | Colour |
|---|---|---|
| Letters and numbers | 36 bold | CREAM |
| Space, Delete, Clear | 28 bold | CREAM |
| Query | 42 bold at x 152, shortened from the **left** when longer than 600 px | CREAM |
| Placeholder | 34 medium, "Search movies and series" | SAND |
| Caret | 3 x 44, 6 px after the text, steady | CREAM |

Shortening from the left keeps the letter just typed on screen. Today `ellipsis_to_fit` hides it.

### Key states

| State | Fill | Label | Outline |
|---|---|---|---|
| Resting | rim colour `1.0 0.94 0.86` at 10% | CREAM | none |
| Focused | Fire | INK | none |
| Pressed, 90 ms after OK | CREAM | INK | none |
| Kept, while the remote is in the results | rim at 22% | CREAM | 3 px CREAM, inside the edge |

Space, Delete and Clear use the same fills. Their width and position already set them apart; a second colour would compete with
focus. Letter on key measures 10.3:1, INK on Fire 9.6:1.

Focus moves in the same frame as the press. No glide, growth or glow. **Reduced motion** changes nothing: the press flash is a colour
change, not movement.

### Results

| Part | Position |
|---|---|
| Title, 50 bold | x 852, y 178, at most 972 wide |
| Facts, 28 | x 852, y 230. Star and rating first, as on Detail |
| Count, 26 | x 852, y 298. "1 result", "8 results", "Searching..." |
| Posters | x 852, 1104, 1356, 1608; y 348 and 708; 216 x 324, corner 22 |
| Ring | 5 px wide, 8 px outside. Fire in the results, CREAM while typing |

- Four columns, two rows visible. More rows scroll by 360, like Movies.
- **Remove the hint line.** Arrows now go where they point, so there is nothing to explain.
- No poster yet: show the title's name on the tile, never an icon alone.
- **Nothing typed:** "Popular now" at y 306 above the same grid, as in mockup `09`. "Search again" needs stored searches and can follow.
- **No match:** `Nothing called "blaqk"` and "Check the spelling, or delete a letter." Focus stays on the keys.
- **Error with results still loaded:** keep the results and show the message in place of the count.

### Moving around

| From | Press | Goes to |
|---|---|---|
| Key, last column or Clear | Right | The result with the cream ring. Nothing if there are no results |
| Space | Right | Delete, then Clear |
| Row 1 | Up | Top bar |
| Columns 1-2, 3-4, 5-6 of the last number row | Down | Space, Delete, Clear |
| Space, Delete, Clear | Up | 4, 6, 8 |
| Result, first column | Left | The kept key |
| Result, any row but the last | Down | The result below, or the last one if that row is short |
| Result, last row | Down | Nothing |
| Result, first row | Up | Top bar |
| Result | Back | The kept key, text unchanged |
| Key | Back | Home, text kept |

Holding an arrow repeats inside the keys or inside the results. Crossing between them, or into the bar, needs a new press.

### Pointer

- Pointing at a key focuses it. Clicking types it, once per click.
- The 12 px gaps belong to the nearest key, so the cursor never falls between two. Every target is then at least 112 x 104.
- Pointing at a result gives it the Fire ring; clicking opens it.
- The wheel over the results moves one row. Over the keys it does nothing.

## 4. Implementation plan

Steps 1 and 2 are independent of the visual work and can ship first.

### Step 1: focus fixes, `app/src/screen.rs`

| Lines | Change |
|---|---|
| 1144 | `Page::Search => elem < 6` |
| 1681 | `search_tile_index(row, col + torbox_ui::search_tile_span(i))` |
| 1685-1691 | Delete the `row == 6 && col == 5` fallback; no key reports column 5 there |
| 1339-1374 | Replace the Left, Right, Up and Down arms with `search_result_step`, below |
| 1413-1424 | Delete. Up from row 1 then falls through to the bar at 1521 |
| before 1427 | On a fresh Right with `col + span == 6` and results present, call `set_search_result(Some(kept))` |

```rust
pub enum ResultStep { To(usize), Keys, Bar, Stay }

/// Four columns. `fresh` is false for a held key, which may not leave the results.
pub fn search_result_step(at: usize, len: usize, key: Key, fresh: bool) -> ResultStep {
    const COLS: usize = 4;
    let last_row = len.saturating_sub(1) / COLS;
    match key {
        Key::Left if at % COLS > 0 => ResultStep::To(at - 1),
        Key::Left if fresh => ResultStep::Keys,
        Key::Right if at % COLS < COLS - 1 && at + 1 < len => ResultStep::To(at + 1),
        Key::Up if at >= COLS => ResultStep::To(at - COLS),
        Key::Up if fresh => ResultStep::Bar,
        Key::Down if at / COLS < last_row => ResultStep::To((at + COLS).min(len - 1)),
        _ => ResultStep::Stay,
    }
}
```

`kept` is `search_kept()`, clamped to the result count. Reset it to 0 whenever the query changes, and use the same value for the
cream ring at `lamplight.rs:4915`, which always uses 0 today.

### Step 2: remember the key

The focused key already survives while the remote is in the results. It is lost when Detail opens.

1. Add `search_key: u32` to `NuvioScreen`. Set it wherever Search opens Detail (`screen.rs:1356`, `1396`, `1536`).
2. In `restore_back_entry`, Search case (`screen.rs:304-308`), add `self.pending_focus.set(Some(self.search_key))`.

### Step 3: one source for key positions

The same numbers are now in `screen.rs:49-54` and twice in `lamplight.rs:4837-4873`. Keep one copy, beside the other tile functions in
`torbox_ui.rs`:

```rust
pub const SEARCH_KEY_X: f32 = 126.0;
pub const SEARCH_KEY_Y: f32 = 286.0;
pub const SEARCH_KEY_W: f32 = 100.0;
pub const SEARCH_KEY_H: f32 = 92.0;
pub const SEARCH_KEY_GAP: f32 = 12.0;

pub fn search_tile_rect(index: usize) -> Rect { /* from pos and span */ }
pub fn search_tile_at(x: f32, y: f32) -> Option<usize> { /* pitch 112 x 104, gaps included */ }
```

Delete `SEARCH_X` to `SEARCH_PITCH_Y` and `search_tile_rect` from `screen.rs` (49-54, 111-120). `place()` at 1765 calls the new function.
`search_tile_pos`, `search_tile_index` and `search_tile_span` stay as they are.

### Step 4: drawing, `lamplight.rs` `draw_search`

| Lines | Change |
|---|---|
| 4788-4790 | Pane `(96, 140, 720, 892)`, corner 28, `glass_impl(.., tinted: false)`. Delete the extra outline |
| 4791-4806 | Field `(126, 170, 660, 84)`, corner 20. Delete the outline, except 2.4 px Fire in text mode |
| 4807-4830 | Text at x 152, centre y 212, size 42, shortened from the left. CREAM caret |
| 4832-4836 | Keep `focus` while in the results and draw that key as Kept |
| 4837-4873 | Use `search_tile_rect`. Keep `rect_batch` |
| 4875-4880 | Delete the per-key outline |
| 4887-4888 | Sizes 36 and 28; CREAM, or INK when focused or pressed |
| 4895, 4971 | `rx = 852.0`; posters at `348.0 + row * 360.0` |
| 4896-4902 | Return early only when there are no results |
| 4949-4953 | Singular and plural count |
| 4966 | Draw the visible rows, with `sync_grid_scroll` and a clip from y 332 |
| 5003 | Ring width 5, corner 30 |
| 5008-5019 | Delete the hint |

The Pressed state needs `key_press_ms` in `State`, counted by `page_animating` so the 90 ms ends without another key.

**GPU cost falls:** 41 outline draws go and nothing is added. Keys stay in one batch.

### Step 5: pointer, `screen.rs` `handle_pointer`

- Motion (559-565): on Search, `search_tile_at` sets `pending_focus` and leaves the results; a poster sets `search_result`.
- Click (670): add `Page::Search`. On a key, call `search_key`. On a poster, reuse the OK path at 1352.
- Scroll (673): move one row when `x >= 852`.

### Step 6: text and tests

| Where | Change |
|---|---|
| `torbox_ui.rs:417`, `1661` | "Del" becomes "Delete", in the list **and** the `match`. Missing the second would type the word |
| `torbox_ui.rs:3506` | `tile("Delete")` |
| `torbox_ui.rs:3513` | Keep. Positions do not change |

New tests:

1. Right from Space visits Delete, then Clear, then stops.
2. The first key's left edge, the last key's right edge and Clear's bottom edge are each 30 from the pane.
3. Every key's centre maps back to it through `search_tile_at`, and so does a point in each gap.
4. `search_result_step`: 1, 4, 5, 8 and 16 results; Down into a short row; a held key never leaves.
5. "Delete" removes one letter and types nothing.

### Check in the simulator

- [ ] Type BE. Right from F enters the results; Left returns to F
- [ ] Down reaches the second row, then the third
- [ ] Up from H lands on B
- [ ] Space, Right, Right lands on Clear
- [ ] Open a result, press Back twice: you are on the key you left
- [ ] The pane keeps its colour as results change
