# Navigation line and Movies/Series grid

Status: proposal. Nothing here is built. All numbers are logical pixels on 1920 x 1080.

The glass top bar becomes one line of words on the picture. On every page except Home it folds down to that page's name, and Back opens
it from anywhere on a top-level page. Movies and Series get the focused title's picture, a third row showing at the bottom, and a
focus ring that stays clear of the art.

It follows `UI-REIMAGINE.md` (one lamp, one picture, one grid) and replaces these parts of it: section 5's top bar, and the Back rows for
Movies, Series, Library, Search and Settings.

Mockups are in `mockups/`, made by `mockups/make_topbar_grid_mockups.py`:

| File | Shows |
|---|---|
| `topbar-grid-01-options.png` | The four navigation ideas compared |
| `topbar-grid-02-home.png` | Home, line at rest. The rest of this Home is `UI-REIMAGINE.md`, not part of this proposal |
| `topbar-grid-03-movies.png` | Movies at rest |
| `topbar-grid-04-movies-line-open.png` | Movies with the remote on the line |
| `topbar-grid-05-series-filters.png` | Series with the remote on the filters |
| `topbar-grid-06-movies-scroll.png` | 45 ms into a row scroll |
| `topbar-grid-07-line.png` | Line and clock: states and measurements |
| `topbar-grid-08-poster-states.png` | Every poster state |
| `topbar-grid-09-every-page.png` | Detail, Library, Search, Settings, loading, empty |
| `topbar-grid-10-motion.png` | Six movements frame by frame, each with its Reduced version |

## 1. What is wrong today

Seen in the running simulator and the code:

- The glass bar sits across the middle of the picture, where faces are.
- The clock is drawn like a button, but it cannot be pressed. Its width changes with the digits.
- From row 4 of Movies, changing page takes 5.4 presses on average. Up has to climb every row first, or Back goes to Home.
- Movies and Series have no picture. The page colour changes with every step instead (`prepare_accent`).
- Grid rings and filters use a redder orange than the bar: `components::FIRE` is (0.95, 0.42, 0.18), `FIRE_DEFAULT` is (1.0, 0.667, 0.298).
- Filter labels are drawn in Inter but measured in National Park (`components::chip` passes face 1).
- The ring is drawn on the poster, so it disappears on orange art.

## 2. Navigation: options and choice

| Option | Presses from row 1 / row 4 | Hides | Verdict |
|---|---|---|---|
| Glass bar, as today | 4.6 / 5.4 | Middle of the picture, always | Back opening it would also give 4.0 |
| Side rail | 4.0 / 4.0 | First poster column while open | Looks like every other TV app. Covers Home's open card |
| Six doors, full screen | 3.2 / 3.2 | The whole page | Loses your place. Costs the most to draw (7.6 Mpx) |
| **One line of words** | **4.0 / 4.0** | **Nothing** | **Recommended** |

Presses are the average from a film in the grid to each of the other five pages, including OK.

The line saves presses because Back opens it, not because of how it looks. It wins on leaving the picture and the posters visible.

### Keys

| Where | Key | Result |
|---|---|---|
| Movies, Series, Library, Settings, Search keyboard | Back | Opens the line on this page's word |
| Top of a page | Up | Same, after the filters if there are any. Needs a fresh press, never a held key |
| On the line | Left, Right | Moves along it. Stops at the ends. The page does not change |
| On the line | OK | Opens that page. On the current page's word, returns to the page |
| On the line | Down | Returns to exactly where you were |
| On the line, not on Home | Back | Goes Home |
| Home, lower shelf | Back | First shelf, as today |
| Home, first shelf | Back | Onto the line, as today |
| Home, on the line | Back | "Leave Nuvio?", as today |
| Filters | Back | Returns to the posters, as today |
| Search results | Back | Returns to the keyboard, as in `UI-REIMAGINE.md` |
| Detail | Back | Returns to the poster you came from, as today |

Back always makes progress: page, line, Home, leave. Today, Back on the bar returns to the page; kept as is, that would trap people in a loop.

On Detail the line shows the section it was opened from ("Movies ›") and opens with Up from the top control.

## 3. The line

### Layout

| Part | Value |
|---|---|
| Centre | y 72 |
| Words | 28, National Park Bold, first letter at x 96 |
| Pill | 52 high (y 46..98), radius 26, word width + 44, 4 apart |
| Pills, x and width | Home 74, 120. Movies 198, 136. Series 338, 124. Library 466, 140. Search 610, 135. Settings 749, 155 |
| Folded | Page name at x 96, then an `Icon::Chevron` 22 x 22, 10 after the name, SAND at 0.8 |
| Pointer area | y 36..108. Open: the pills. Folded: x 74 to 20 past the chevron |

### States

| State | Look |
|---|---|
| Home, remote elsewhere | All six words. Home in CREAM on a pale pill (1.0, 0.94, 0.86, 0.16), the others in SAND |
| Other pages, remote elsewhere | Folded: name in CREAM, chevron |
| Open | Focused word INK on a `fire()` pill. Current page keeps the pale pill if focus has left it |
| Pressed | No separate state. OK acts on key down and the page change is the answer |
| Pointer over a word | Same as focused. Pointer over the folded name opens the line |

While the line or the filters have focus, the poster you left keeps a cream ring.

### Keeping it readable

No pane. The top of the picture is darkened only as much as that picture needs:

- `peak`: 98th percentile brightness behind the words and the clock, after the draw tint
- `alpha = clamp(1 - 0.29 / peak, 0, 0.70)`
- Flat ground colour (0.020, 0.011, 0.024) at `alpha` over y 0..104, fading to nothing at y 200

`build_sky` finds `peak` once, on the worker that already decodes the picture. In the 1280 x 720 texture the areas are x 40..667 and
x 1133..1227, both y 53..101. Results: Interstellar 0.27, Blade Runner 2049 0.50, Severance 0.67, plain white 0.67.

Lowest contrast measured in the mockups is 5.2 to 1, on plain white. With real pictures it is 5.6 to 1.

## 4. The clock

- A label: 28 National Park Bold, SAND, no pane. Centred on y 72, ending at x 1824.
- Each digit is centred in an 18 px cell and the colon in a 10 px cell, so 10:08 and 11:11 are both 82 wide.
- It never takes focus and does not move or fade when the minute changes.
- Same place on every page. Hidden in the player and the launch screen, as today.

## 5. Movies and Series

One page component, two sets of data.

### Layout

| Part | Today | New |
|---|---|---|
| Title, 50 bold | y 178 | y 146 |
| Facts, 28 | y 230 | y 198 |
| Filters, 48 high | y 310 | y 262 (238..286) |
| Filters to posters | 14 | 26 |
| First row | y 348 | y 312 |
| Posters | 216 x 324, radius 22 | Same |
| Pitch | 252 x 360 | Same |
| Rows | 2 | 2, plus the top 48 px of a third from y 1032 |
| Scroll clip | y 332 | y 294, with an 18 px fade while moving |

Row 2 ends at y 996. The third row says "there is more" without a scrollbar.

### Picture

- The focused title's backdrop, y 0..294, full width, same scale and position as Home: `tex_uv` v 0.040..0.312.
- Tint 0.88 neutral, as on Detail.
- Darkened towards the posters: alpha 0 at y 30, 0.24 at 110, 0.60 at 200, 0.90 at 262, 1.0 at 294.
- Darkened behind the title: one `grad4`, x 0..1360, y 0..294. Left edge 0.30 at the top and 0.92 at the bottom, right edge 0.
- No backdrop: the plain canvas, same layout.

### Caption

Title and facts stay top left. Facts run: star and rating, year, length, two genres. Series with progress add "Next: S2 E4". Posters
have no text under them.

### Poster states

| State | Look |
|---|---|
| Resting | `tex_rest`, no rim |
| Focused | Full colour. Ring 5 wide in `fire()`, outer edge 8 outside the poster, radius 30, so 3 px of page shows between |
| Kept (remote on line or filters) | Full colour, same ring in CREAM |
| Poster on its way | Flat tile (1.0, 0.94, 0.86, 0.07). No icon, no shimmer |
| No poster exists | Same tile with the title, 28 bold |
| Either tile, focused | Tile at 0.10, with the ring |

Nothing grows. Scaling a poster resamples it and pushes into its neighbours, and light plus ring already reads from the sofa.

### Filters

- 26 National Park Bold, 22 side padding, 8 apart. Rest SAND, chosen CREAM on the pale pill, focused INK on `fire()`.
- Up from the first row lands on the chosen filter. Left and Right move. OK applies it and puts focus on the first poster.
- Movies ends at x 1485 and Series at x 1363, so neither list scrolls.

### Loading, empty, failed

| State | Title line | Second line | Focus |
|---|---|---|---|
| Loading | Filter name | "Loading movies", only after 400 ms | First tile |
| Empty | "Nothing here right now" | "Choose another filter." | Stays on the filter |
| Failed | "Couldn't load movies" | "Check the TV's connection, then press OK to try again." | On the filter; OK retries |

## 6. Motion

Nothing moves unless the remote moved it. Nothing loops. Every movement can be interrupted, and a new press starts from what is on screen.

| Movement | Full | Reduced |
|---|---|---|
| Open the line | Name slides from the margin to its place, `PILL` spring. Pill warms in 90 ms. Other words fade in from 30 to 150 ms | Next frame |
| Close it with Down | The reverse. Other words fade out in 90 ms (`LEAVE_MS`) | Next frame |
| Along the line | Pill glides, `PILL` spring. Letters are dark only where the pill covers them | Next frame |
| Open a page | Chosen word slides to the margin, `PILL` spring, while its pill fades in 120 ms. Page fades from 0.12 and rises 11 px, 200 ms (`PAGE_MS`) | 80 ms fade |
| Poster to poster | New poster gains colour in 120 ms, old one loses it in 160 ms. Ring opens from 3 to 8 px in 140 ms, out-cubic. Caption 0.3 to 1.0 in 120 ms | Next frame |
| Scroll a row | Rows move on the `GRID` spring. The ring stays still | Next frame |
| Apply a filter | New posters fade up in 160 ms | Next frame |
| Picture follows | After 650 ms of rest: old out 200 ms, new in 300 ms, as on Home | 80 ms fade |

- `GRID` (k 1300, zeta 0.96) has 39 px left after 100 ms and under 1 px after 200 ms.
- `PILL` (k 1500, zeta 0.92) has 7% left after 100 ms. It overshoots by about 0.1%, which is not visible.
- While a key is held, skip the poster fade: only the newest poster is lit.
- Movies to Series uses the 140 ms fade today, because `page_depth` is the same for both. Opening from the line should count as deeper.
- This is not the rejected lamp flight. No light crosses the screen; only the word you chose moves, within its own line.

## 7. Cost

The figures below count filled pixels in the mockup renderer. They compare designs; they are **not TV timings**.

| Screen | Mpx filled |
|---|---|
| Movies today | 4.21 |
| Movies, new, as the mockup draws it | 5.00 |
| Movies, new, without painting ground under the picture | about 4.4 |
| Movies, new, scrolling | 5.42 |
| Movies, new, title without a backdrop | 3.15 |

- **Where it comes from:** the picture and its shading are added. The hairline rings on 13 resting posters go; each one covers a whole poster.
- **Ground:** skip it under the picture whenever the picture is at full alpha. That is the step from 5.00 to about 4.4.
- **The line:** draw it directly and drop its `FrameCache`. At rest it is 2 thousand pixels, 13 thousand open. The cached strip blends
  1920 x 88, or 169 thousand, every frame and is redrawn on each frame of a glide. If draw calls turn out to matter more on the TV, put the
  cache back; the line still works as a cached strip.
- **Idle:** no animation, no extra redraws, no blur, no new full-screen pass.
- **Text:** words are cached by the glyph cache (160 entries on the TV). The clock adds at most 11: ten digits and a colon.

### Textures and uploads

- **Posters:** `MAX_PLATES` must go from 28 to 42. Three visible rows plus one arriving is exactly 28, which leaves no room and would evict
  posters about to be shown. Cost: 14 x 240 x 360 x 3 bytes, about 3.6 MB.
- **Pictures:** `MAX_SKIES` stays at 4. One upload of 2.8 MB at most per rest of 650 ms, none while skimming.
- **Existing bug:** `upload_pending` limits uploads to 2 per frame only while `animating()` is true, and that does not include
  `grid_scroll`. A scroll can upload a whole row, 1.8 MB, in one frame. Include the grid scroll in that check.

### Limits to hold on the TV

- No dropped frames during a held Down through 10 rows.
- No redraws while idle, except for the clock.
- If Movies cannot keep up with the picture, use the no-backdrop version for the page. The layout does not change.

## 8. Implementation plan

Each step can ship alone. Files are `app/src/` unless noted.

1. **Shared fixes.** `components.rs`: replace the local `FIRE` with `lamplight::fire()`, and use `FACE_BOLD` in `chip`. `lamplight.rs`:
   count `grid_scroll` as movement in `upload_pending`.
2. **Ring.** `components::poster_ring`: nothing at rest, otherwise `rring` on the poster grown by 8 with radius 30 and width 5. Takes the
   outset so step 5 can animate it. Library and Search results get it too.
3. **Grid layout.** `components::Grid::BROWSE.y` to 312. `draw_catalog`: new title, facts, chip and clip positions, 3 rows at rest and 4 while
   moving, tiles instead of icons. Update `Grid::at` and its tests for the partial row. `crates/render`: `MAX_PLATES` to 42.
   `start_row` already keeps focus in the second row, so the ring can stand still: draw it once, after the posters, without the scroll offset.
4. **Picture.** Split `tick`'s backdrop phases from Home's `row_items`, so the page supplies the focused title and the time focus last
   changed. Give `draw_backdrop` a height and a ramp. `build_sky` also returns `peak`. On Movies and Series, take the canvas tint from the
   picture shown, not from `prepare_accent`. Add the Reduced 80 ms branch, which these phases lack today.
5. **Focus light.** One new piece of state: previous poster id, and when focus changed. `page_animating` returns true for 160 ms after it.
6. **The line.** `nav_pill_layout` starts at x 74 with the new sizes; `pointer_bar_hit` follows it. `top_bar_with_pill` becomes the line.
   `draw_top_bar` keeps the `bar_pill` springs and gains a `bar_name` spring for the word's x. Letters under a moving pill are
   drawn with two `Painter::clip` passes, at most two words, only while it moves.
7. **Keys.** `screen.rs`: on top-level pages, Back calls `set_bar_focus(Some(active_section()))` instead of `torbox_ui::back`. Back on the line
   calls `open_section(0)` unless already on Home. OK on the current word only closes the line. In `enter_page`, a page opened from the line counts as deeper.
8. **Library and Search.** Move Library from its 406 px pitch to this grid. Search takes the line and the ring only.

Tests to add: slot positions, clock width for 10:08 and 11:11, the Back sequence on each page, pointer hits on the partial row, and ring
position unchanged during a scroll.

## 9. Risks

- **Back changes meaning.** People used to Back going straight Home need one more press. It is the heart of the proposal, so try it first.
- **Hidden destinations.** Off Home, five of the six words are folded away. The chevron and Home's full line are the only hints.
- **Movies and Series reload on every visit.** `open_catalog` clears the list and resets the filter, so even a cached page shows tiles for a
  moment. That weakens the page change. Keep the last list per kind.
- **Pointer on the grid.** Today hover does nothing on Movies and Series; only a click works. If hover moved focus, `start_row` would scroll the
  page under the pointer. Hover needs the first visible row held still, and is left out of the plan.
- **Not checked on a TV.** Frame times and readability from the sofa have not been tested on hardware.

## 10. Questions

1. Should Back open the line, as proposed, or keep going straight Home? If it goes Home, the line still works, but leaving row 4 stays at 5.4 presses.
2. Should the line fold to the page's name, or always show all six words? Folding is recommended. Always open is easier to discover and needs
   no extra space.
3. Should Library move to this grid in the same release? Recommended, straight after Movies and Series.
