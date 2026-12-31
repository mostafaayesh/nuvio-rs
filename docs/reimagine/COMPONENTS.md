# Lamplight components

31 December 2026. A plan, not built. Line numbers refer to commit `e4d00d1`; `lamplight.rs` unless another file is named.
Companion to `UI-REVIEW.md` (defects) and `KEYBOARD-REDESIGN.md` (Search).

## 1. Why

Every page draws its own version of the same few things. The copies have drifted, and several bugs come straight from that.

| Thing | Copies | How they differ |
|---|---:|---|
| Focus ring on a picture | 5 | Home 4 px on the edge (4667), Movies 4 px on the edge (6846), Search 4 px at 8 (5003), Library 5 px at 9 (7237), episodes 5 px at 9 (6277) |
| Poster | 5 | Corner 22, 24 or 28; three placeholder colours; captions on two pages |
| Poster grid | 3 | Movies starts at 348 with pitch 360, Library 232 and 406, Search 340 and 360 |
| Row or button that fills with Fire | 7 | Corner 18, 20, 22, 24 or 34; text 26, 28 or 29; some add a cream outline |
| Page title | 5 | 50 or 54 px, at y 168, 172 or 178 |
| Facts line | 4 | "IMDb 7.7", "★ 7.7" or no rating; "143 min" or "2h 23m" |
| Glass with an extra outline on top | 4 | `glass` already has a rim, then 4790, 6899, 6937 and 7367 add another |
| Text sizes | 17 | 21, 22, 24, 25, 26, 28, 29, 30, 32, 34, 36, 38, 40, 50, 54, 64, 84. The spec has 8 |

**The costliest copy is geometry.** Movies is drawn at y 348 with pitch 360, but the pointer still tests y 256 with pitch 394
(1424-1425). Clicking a filter opens a film.

So the main rule is: **one function returns a component's rectangles. Drawing, pointer and focus all call it.**

## 2. Where it lives

New file `app/src/components.rs`, declared in `main.rs`.

Not in `crates/ui`. That crate's widgets belong to a different design, and these need Lamplight's palette and National Park.

- **Pure drawing.** Components take plain values. They never lock the model, start a request or read preferences.
- **Only existing `Painter` calls:** `rect`, `rect_batch`, `rect_rimmed_w`, `rring`, `tex`, `tex_rest`, `clip`, and `icons::draw`.
- **No new dependency, shader, blur or full-screen pass.**
- **No complexity exemptions** in the new file. More than five arguments means a struct.

### Tokens

```rust
pub const LEFT: f32 = 96.0;
pub const RIGHT: f32 = 1824.0;
pub const COL: f32 = 252.0;          // 216 + 36
pub const POSTER_W: f32 = 216.0;
pub const POSTER_H: f32 = 324.0;
pub const ROW: f32 = 360.0;          // grid row pitch
pub const NAME_Y: f32 = 178.0;       // replaces TITLE_Y 168
pub const FACTS_Y: f32 = 230.0;      // replaces SUBTITLE_Y 220
pub const CHIPS_Y: f32 = 310.0;      // centre, as drawn now
pub const GRID_Y: f32 = 348.0;       // replaces BODY_Y 256 on grid pages
pub const PANE_Y: f32 = 140.0;       // top of keyboard and settings panes

pub const RING_OUT: f32 = 8.0;
pub const RING_W: f32 = 5.0;

pub const R_PANE: f32 = 28.0;        // panes, open card, dialog
pub const R_POSTER: f32 = 22.0;      // posters, rows
pub const R_KEY: f32 = 20.0;         // keys, query field
// buttons, chips and pills: half their height
```

| Type token | px | Use |
|---|---:|---|
| `CODE` | 72 | Sign-in code |
| `TITLE` | 50 | Page title |
| `HEADING` | 38 | Open card, pane heading, dialog |
| `KEY` | 36 | Letters on keys (`KEYBOARD-REDESIGN.md`) |
| `SHELF` | 32 | Shelf name, empty-state heading |
| `ITEM` | 30 | Setting name |
| `BODY` | 28 | Buttons, facts |
| `SMALL` | 26 | Chips, top bar, card text |
| `MIN` | 24 | Badges, second lines. Nothing is smaller |

The query field (42) and Detail's film text (30) stay as their own designs set them.

### States

```rust
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Look { Rest, Focused, Kept, Disabled }
```

| Look | Text control | Picture |
|---|---|---|
| `Rest` | Pale wash or nothing; SAND or CREAM text | `tex_rest`, no ring |
| `Focused` | Solid Fire, INK text | Full colour, Fire ring |
| `Kept`: chosen, or the remote is elsewhere | Rim colour at 20%, CREAM text | Full colour, CREAM ring |
| `Disabled` | Rim at 5%, CREAM text at 36% | not used |

Loading is not a `Look`. It belongs to components that hold data, and shows as a flat tile in the final position.

### Rules for every component

1. Exactly one `Focused` on screen. A disabled control never holds focus.
2. Focus colour is always `fire()`. Artwork colour never reaches it.
3. Words fill, pictures get a ring. Never both, and no cream outline on a Fire fill.
4. Text is centred on the shape's middle with `text_vcenter`, never placed by a hand-tuned offset.
5. Outer edges sit on 96 and 1824. Only a ring (8 px) or a shelf neighbour may pass them.
6. No glass on glass. Inside a pane, use a flat wash.
7. Focus changes nothing's size or position.
8. Every target is at least 48 px high.

## 3. The components

### GlassPane

- **Recipe:** shadow, body with rim, top lift: the three draws `glass_impl` makes now. Shadow moves from 10 to 4 px below.
- **Tokens:** corner `R_PANE`; the top bar uses half its height.
- **States:** none. A pane is never focused.
- **Invariant:** tint is always chosen by the caller. Only the open card is tinted.
- **Replaces:** `glass`, `glass_impl` (2168-2225) and the outlines at 4790, 6899, 6937, 7367.

```rust
pub enum Tint { None, Title([f32; 4]) }
pub fn glass_pane(p: Painter, r: Rect, radius: f32, tint: Tint);
```

### FocusRing

- **Recipe:** one `rring`, 5 px wide, its outer edge 8 px outside the picture, corner + 8.
- **States:** `Focused` Fire, `Kept` CREAM, otherwise nothing.
- **Invariant:** always CREAM or Fire at full alpha. `rring` fades at about alpha squared (`crates/ui/src/lib.rs:1418`), so faint
  rings nearly vanish but still cost a draw.
- **Replaces:** 4665-4667, 5003, 6277-6280, 6846, 7231-7237.

```rust
pub fn focus_ring(p: Painter, r: Rect, radius: f32, look: Look);
```

### Button

- **Recipe:** pill 68 high. Icon 34 centred 42 from the left, label 28 bold at 70, detail 26 medium 12 after it, 32 on the right.
  Without an icon: 36 on each side.
- **Kinds:** `Primary` rests at 24%, `Secondary` at 14%, `Icon` is 84 wide and shows only its icon.
- **States:** all four looks. The press scale (`pressed_rect`, 5414) stays outside and passes in the adjusted rectangle.
- **Replaces:** `draw_detail_button` (5154), the source button drawn by hand (5601-5637), "Browse movies" (7127-7143), `action_row`
  (7304) and Cancel on the TorBox page.

```rust
pub enum ButtonKind { Primary, Secondary, Icon }
pub struct Button<'a> {
    pub label: &'a str, pub detail: &'a str,
    pub icon: Option<Icon>, pub trailing: Option<Icon>, pub kind: ButtonKind,
}
impl Button<'_> {
    pub fn width(&self) -> f32;
    pub fn draw(&self, p: Painter, r: Rect, look: Look);
}
```

### Chip and ChipRow

- **Recipe:** pill 48 high, 22 inside on each side, 8 between chips, label 26 bold. An optional count follows the label.
- **States:** `Focused`, `Kept` for the filter in use, `Rest` with no fill.
- **Used by:** Movies and Series filters; Library filters and Detail quality groups when they are built.
- **Replaces:** `draw_catalog_filters` (6628), which uses a Fire outline where the spec asks for a fill, and the quality strip (5699-5705).
- Season tabs (6016-6097) take the fill and colours only. Their height (52) and sliding pill are deliberate.

```rust
/// Pure, so it can be tested without fonts.
pub fn chip_rects(widths: &[f32], x: f32, center_y: f32) -> Vec<Rect>;
pub fn chip(p: Painter, r: Rect, label: &str, look: Look);
```

### PosterCard

- **Recipe:** 216 x 324, corner 22. `tex_rest` at rest, `tex` when focused or kept, then one mark, then the ring.
- **Marks,** one at most: progress bar 6 px high, 24 from the bottom; else `New`, bottom left; else a tick, top right. All CREAM.
- **No picture:** flat rim-colour tile with the **title's name**, 28 bold, up to five lines. Never an icon alone.
- **Invariant:** no caption and no resting outline.
- **Replaces:** 4649-4662, 4700-4727, 4547-4561, 4966-5007, 6820-6886, 7205-7299 and four copies of the `Icon::Show` placeholder.

```rust
pub enum Mark { None, Progress(f32), New, Seen }
pub struct Poster<'a> { pub tex: Option<u32>, pub name: &'a str, pub mark: Mark }
impl Poster<'_> { pub fn draw(&self, p: Painter, r: Rect, look: Look); }
```

### PosterGrid

- **Recipe:** position and scrolling only. Seven columns, or four for Search.
- **Used by:** Movies, Series, Library, Search.
- **Replaces:** the grid sums in `draw_catalog`, `draw_library`, `draw_search`, `pointer_catalog_item` (1414), `pointer_library_item`
  (1464), and `catalog_rect` and `library_rect` in `screen.rs` (83, 92).

```rust
#[derive(Clone, Copy)]
pub struct Grid { pub x: f32, pub y: f32, pub cols: usize }
impl Grid {
    pub const BROWSE: Grid = Grid { x: 96.0, y: 348.0, cols: 7 };
    pub const RESULTS: Grid = Grid { x: 852.0, y: 348.0, cols: 4 };
    pub fn start_row(self, selected: usize, len: usize) -> usize;
    pub fn rect(self, index: usize, start_row: usize, scroll: f32) -> Rect;
    pub fn at(self, x: f32, y: f32, start_row: usize, len: usize) -> Option<usize>;
    pub fn step(self, at: usize, len: usize, dir: Dir) -> Option<usize>;
}
```

`step` holds the focus rules once: Left and Right stop at the row's ends, and Down into a short row lands on its last title. The
`search_result_step` in `KEYBOARD-REDESIGN.md` becomes a thin wrapper that decides when to leave the grid.

### OpenCard

- **Recipe:** tinted GlassPane 720 x 324, poster flush left, text column at x + 248, 456 wide, FocusRing around the whole card.
- **Text:** title 38, up to two lines; facts 26; middle 26, up to three lines; foot 28 with an action word and a detail.
- **States:** `Focused`, or `Kept` while the remote is in the bar.
- **Invariant:** an empty line is left out. "Plot unknown." counts as empty.
- **Replaces:** 4642-4685. Used only by Home, but worth separating so `draw_page` can lose its exemption.

```rust
pub struct OpenCard<'a> {
    pub poster: Poster<'a>, pub facts: &'a str, pub about: &'a [String],
    pub action: &'a str, pub detail: &'a str, pub tint: Tint,
}
```

### Shelf

- **Recipe:** SectionHeader at y 556, OpenCard at 588, resting posters from x 852 every 252, the previous poster at x -156 so its last
  60 px show.
- **States:** loading draws flat tiles in the same places.
- **Replaces:** `draw_home_sliver` (4504), `draw_home_next_shelf` (4533) and the strip in `draw_page` (4687-4728).

```rust
pub fn shelf_rect(rank: i32, slide: f32) -> Rect;   // -1 previous, 0 open card, 1.. resting
pub fn shelf_at(x: f32, y: f32, slide: f32) -> Option<i32>;
```

### PageTitle and SectionHeader

- **PageTitle:** title 50 bold at y 178, facts 28 medium at y 230. Shortened, never shrunk.
- **SectionHeader:** 32 bold CREAM for the current shelf, 28 medium SAND for the next one. Name only, no "Down".
- **`facts_line`** builds the text: star and rating, year, `2h 23m`, two genres. One order everywhere.
- **Replaces:** 4917-4948, 6692-6732, 7049-7058, 7105, 7352, 7547, and the facts part of `focus_view` (2393-2419).

```rust
pub fn page_title(p: Painter, x: f32, max_w: f32, title: &str, facts: &Facts);
pub fn section_header(p: Painter, x: f32, y: f32, name: &str, current: bool);
pub struct Facts { pub rating: Option<String>, pub rest: String }
impl Facts { pub fn of(item: &MetaPreview) -> Self; }
```

### ListRow

- **Recipe:** corner 22, optional mark at 36, label 28 bold at 72 (or 32 without a mark), second line 24 medium, value on the right.
- **Heights:** 72 for one line, 76 for two.
- **States:** `Focused`, `Kept`, `Rest` with no fill.
- **Used by:** the source list and TorBox files. Settings sections use the 72 px form with label 30.
- **Replaces:** 5710-5761, 6900-6931 and the rows in `draw_torbox_downloads` (7535).

```rust
pub struct ListRow<'a> {
    pub mark: Option<Icon>, pub label: &'a str, pub detail: &'a str,
    pub value: &'a str, pub value_detail: &'a str,
}
```

### SettingRow

- **Recipe:** 1160 x 104, corner 22, pitch 120. Name 30 bold, one sentence 26 medium, value on the right. An on/off setting has a switch
  76 x 42.
- **States:** focus is a **ring**, with the fill going from 7% to 15%. This follows the spec, which treats a setting as a picture: a Fire
  fill 1160 px wide is the brightest thing in the app and hides the switch.
- **Replaces:** `draw_settings_rows` (6985) and `draw_settings_account_card` (6934).
- **Needs first:** a `Setting` enum in place of label text. `settings_toggle` (`torbox_ui.rs:1183`) matches on how a label begins,
  so changing a word breaks the setting.

```rust
pub enum SettingValue<'a> { Switch(bool), Text(&'a str), Action }
pub struct SettingRow<'a> { pub name: &'a str, pub about: &'a str, pub value: SettingValue<'a> }
```

### EmptyState

- **Recipe:** heading 32 bold CREAM, one sentence 26 medium SAND 50 px below, an optional Button 60 px below that.
- **Place:** the content's top left corner: x 96 (852 on Search), y 420.
- **Invariant:** if the page has nothing else to focus, the button exists and has focus.
- **Copy:** what happened, then what to do. No "catalog", "metadata" or service names.
- **Replaces:** 4598-4607, 4896-4913, 6130-6150, 6734-6755, 7106-7144.

### Dialog

- **Recipe:** black at 55% over the whole screen **including the top bar**, GlassPane 720 x 260 centred, heading 38, one sentence 26, two
  Buttons.
- **States:** the safe button has focus first. Back always means the safe one.
- **Used by:** Leave Nuvio, Clear watch history, Sign out.
- **Replaces:** `draw_leave_confirm` (4741), which has no buttons and treats every key except OK as "stay".
- **Invariant:** while it is open nothing below shows Fire, and the pointer reaches only its buttons.

```rust
pub struct Dialog<'a> { pub title: &'a str, pub about: &'a str, pub safe: &'a str, pub act: &'a str }
pub fn dialog_rects(safe_w: f32, act_w: f32) -> (Rect, Rect, Rect);  // pane, safe, act
```

### KeyboardKey

- **Recipe, sizes and states:** `KEYBOARD-REDESIGN.md`, section 3. All fills go through one `rect_batch`.
- **Replaces:** 4837-4892.

### Small shapes

| Component | Recipe | Replaces |
|---|---|---|
| `Badge` | Pill 40 high, 24 bold, 14 inside | `pill` (5054), "Airs …" at 22 px (6269) |
| `Progress` | 6 px, corner 3, CREAM on CREAM at 30% | 6237-6246, 7244-7258 |
| `Tick` | CREAM disc 36, INK check 26 | 6251-6260 |

## 4. Do not merge these

| Shape | Why it stays separate |
|---|---|
| Playback pills, line, handle, track lists | Smoke, not glass. They sit over moving video, change brightness for HDR and must stay cheap |
| Paused label | It belongs to the playback set. It should use `player_smoke`, not a Badge |
| Stats cards | A dense table with its own column widths |
| Skip prompt and next-episode card | They fade in over a film and have their own timing |
| Splash and lamp leap | One-off artwork |
| Top bar pill | It slides on a spring and its text never moves. A ChipRow would lose that |
| Source pane background | Solid on purpose: rows must stay readable over any picture. Its rows are ListRows |
| Episode tile | 324 x 182 with its words inside the picture. Shares FocusRing, Progress and Tick, not PosterCard |

## 5. GPU cost

Nothing here adds a draw. These go away:

- **Resting outlines:** 14 on a Movies page, up to 8 on Search and 5 on Home. Each covers a whole poster and is almost invisible.
- **41 outlines** on the Search page's keys, field and pane.
- **Second outlines** on four glass panes.
- **Two captions per poster**, 28 text draws on Movies.

Chips, keys and setting rows can each go through one `rect_batch`, with the per-shape fallback `draw_search` already has.

## 6. Order

Each step ships alone and leaves every page working.

| # | Step | Fixes at the same time | Risk |
|---:|---|---|---|
| 1 | Tokens, colours, text helpers and glass move to `components.rs`. No visible change | | low |
| 2 | `Grid`, `PosterCard`, `FocusRing` in Movies and Series, drawing **and** pointer | Overlapping captions, wrong click targets, ring on the edge | medium |
| 3 | The same for Library and Search results | Library's older layout, unreachable results | medium |
| 4 | `PageTitle`, `Facts`, `EmptyState` | Five title positions, "143 min" | low |
| 5 | `Dialog` | Leave dialog, Clear history without asking | low |
| 6 | `Chip` | Filter focus; ready for Library filters and quality groups | low |
| 7 | `Setting` enum, `SettingRow`, `ListRow` for sections | Settings against mockup `16` | medium |
| 8 | `KeyboardKey` | `KEYBOARD-REDESIGN.md` steps 3 and 4 | low |
| 9 | `Button`, `Badge`, `Progress`, `Tick` | Detail, last because it looks right today | low |
| 10 | `Shelf`, `OpenCard` | Sliver, card text, `draw_page` exemption | medium |

Steps 2 and 3 come first because they fix the most visible defects and remove the most repeated code.

**Done when**

- [ ] `rring` appears in browse pages only inside `components.rs`
- [ ] No page file contains 216, 324, 252 or 360 as a number
- [ ] `draw_catalog`, `draw_library` and `draw_search` have no complexity exemption
- [ ] No text below 24 px

**Tests,** none of which need a GPU:

1. `Grid::at(rect(i).center())` returns `i` for every visible title, on both grids and at every start row.
2. `Grid::step`: row ends, short last row, one title, none.
3. `chip_rects` for the longest filter list ends before 1824.
4. `dialog_rects`: both buttons are inside the pane and do not touch.
5. `Facts::of`: missing rating, year or runtime leaves no stray separator.
