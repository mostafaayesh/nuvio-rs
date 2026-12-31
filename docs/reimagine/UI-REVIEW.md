# Review of the reimagined UI

31 December 2026. Checked against `UI-REIMAGINE.md` (the spec) and its mockups.

- **Line numbers** refer to commit `e4d00d1`. No file name means `lamplight.rs`.
- **Later commit:** `95dadaa` landed during the review. It changed no layout. It did cause defect 2.
- **How it was checked:** every page in the WSLg simulator at 1920 x 1080, using a separate instance.
- **(code)** marks what was only read, not seen running: all pointer behaviour, playback and the Leave dialog.
- Nothing was checked on the TV.

See also `KEYBOARD-REDESIGN.md` (Search) and `COMPONENTS.md` (shared parts).

## 1. Verdict

The structure is right: shelves, title at the top left, filters, keyboard beside results, settings in sections. The top bar, Detail
and the Home card already look finished.

Three things hold it back:

1. **The remote gets stuck.** Settings, Detail and Search each have places where an arrow does nothing or goes the wrong way.
2. **Some content never appears.** Two Home shelves and one movie filter are always empty.
3. **Pages do not share parts.** Rings, grids, titles and rows differ from page to page, and Movies responds to clicks in the wrong place.

## 2. Fix list

### P0: broken

| # | Defect | Where | Change |
|---:|---|---|---|
| 1 | **Detail: with a resume point, Left never gets back to Resume.** It bounces between Library and Start over | `screen.rs:905-909` | Library + Left always goes to `Play` |
| 2 | **Movies > Highly rated is empty.** Live check: 0 titles, against 38 before `95dadaa`. Series fell from 52 to 6 | `fetch_highly_rated`, `torbox_ui.rs` (565 in `95dadaa`) | Back to 4 pages of `top`. The spec already rules out `imdbRating` |
| 3 | **Home never shows "New movies" or "Highly rated".** The day is parsed from `23T00:00:00.000Z`, which fails for every Cinemeta title | `age_days`, `shelves.rs:110` | Parse `text.get(..10)?`. The tests pass because they use `2024-06-01`; add one with the full form |
| 4 | **Settings: Up never reaches the top bar.** Back to Home is the only way out | `move_settings` 1172-1176; `screen.rs:1516-1519` | Return `false` on Up at section 0, then focus bar item 5 |
| 5 | **Leave Nuvio? can never open.** Home handles its keys before the code that opens it | `screen.rs:1227`, `510-513`, `1304-1307` | Handle `leave_confirm`, and Back on the bar, in `step_lamplight` |
| 6 | **Search focus:** Right cannot enter the results, Down leaves them, Space blocks Right | `KEYBOARD-REDESIGN.md` F1-F7 | Step 1 there |
| 7 | **Movies, Series: clicks land on the wrong title (code).** Clicking a filter opens a film | `pointer_catalog_item` 1424-1425 | `Y0` 348, `PITCH_Y` 360; add filter hit areas |

### P1: visibly wrong

| # | Defect | Where | Change |
|---:|---|---|---|
| 8 | Movies, Series: the second row covers the first row's captions | 6850-6886 | Delete both captions. The title at the top replaces them |
| 9 | Two orange things at once: a filter or the bar is focused and the poster keeps its Fire ring | 6846, 7237 | CREAM ring while focus is elsewhere |
| 10 | Home: hard horizontal line at y 624, where the picture ends | 7653-7661, `paint_canvas` 2468 | See Home, below |
| 11 | Home: the previous poster touches the open card and shows its **left** side | 4518, 4527 | Rect `(0, 588, 60, 324)`, UV `0.722..1.0` |
| 12 | Home: the next shelf is blank tiles until you have visited it | 4611-4634 | Also queue the first 7 posters of `row + 1` |
| 13 | Home: a started title reads "S1 E1 · 4K · Dolby Vision · Atmos · 9.8 G…", then "Plot unknown." | `history.rs:411`, 2459 | See Home, below |
| 14 | Clear play history erases at once, without asking | `torbox_ui.rs:1184` | Use the dialog |
| 15 | Settings > About: Right moves focus into an empty pane and it vanishes | 1182-1186 | Stay on the section when it has no rows |
| 16 | Holding Left or Right on a filter moves the hidden poster focus instead (code) | `screen.rs:1439`, `1445`, `1472` | Accept repeats, and return `Handled::Yes` in the last arm |

### P2: consistency

| # | Defect | Where |
|---:|---|---|
| 17 | Focus ring drawn five ways | Section 4 |
| 18 | Page titles at three heights and two sizes | Section 4 |
| 19 | Focused filter has an outline; the spec asks for a Fire fill | 6636-6644 |
| 20 | "143 min" and "IMDb 7.7" here, "2h 35m" and "★ 8.0" on Detail | 6704-6721 |
| 21 | Text below 24 px: 21 in Movies, 22 in Settings and on "Airs" badges | 6882, 6972, 6269 |
| 22 | Left and Right wrap to the next row in grids | `screen.rs:1708-1715` |
| 23 | "New" lists unreleased and unrated titles | `catalog_request`, `torbox_ui.rs` |

## 3. Page by page

### Top bar

**Works:** hugs its words, separate clock, neutral over any picture, clear current page. Present on every browsing page.

- The shadow is 10 px below (2181); the spec says 4. It shows as a second edge over bright pictures.
- Pointer and drawing share `nav_pill_layout`. This is the pattern every other component should follow.

### Home

**Works:** the open card, the fixed slot, shelf order, shelf memory, and the next shelf below. Best page in the app.

- **Line at y 624.** The picture fades to the bottom canvas colour, but the canvas at that height is still lighter and tinted. In
  `paint_canvas`, blend `top` towards `bot` by `sky_alpha`. The two then meet, with no extra draw.
- **Card for a started title.** Spec: "S3 E7 · One Minute", when you watched it, a progress bar, "Resume, 24m left". Now: source facts, a
  synopsis, and an end time based on the **full** length. Leave `entry.facts` out of `progress_label`, and use the remaining time.
- **"Plot unknown."** is Cinemeta's own text. Treat it as empty.
- **"Popular series · Down"** (2450): show only the name. The posters below already say there is more. On the last shelf it names the
  shelf *above*, at the bottom of the screen.
- Ring is 4 px on the card's edge (4667). Spec: 5 px, 8 px outside.
- Card text is 24 where the spec says 26, and the foot 26 where it says 28 (4677-4684).

### Movies and Series

**Works:** title and facts describe the focused poster. Two full rows. Filters apply on OK. Back restores the exact poster.

- Ring sits on the poster's edge (6846). On an orange poster it nearly disappears.
- No picture behind the title. The spec shows it down to y 372, so these pages still look plainer than Home and Detail.
- "Loading..." and "No titles in this catalog." (6735, 6746) should be flat tiles and "Nothing here right now".
- The resting outline (6848) is almost invisible and costs one draw per poster. Remove it.

### Search

**Works:** letters and results visible together, even last row, ring outside the poster.

- Alignment, focus and drawing are covered in `KEYBOARD-REDESIGN.md`. In short: uneven insets (28, 27, 20, 42), results 12 px off the grid, a
  hint drawn over the posters, and only 8 of 16 results reachable by eye.

### Library

**Works:** newest first, progress on started films, and the only grid whose ring follows the spec's idea (5 px, 9 out).

- It still has the old layout: "Library" at 54 px, grid at y 232, pitch 406. Move it to 348 and 360 and show the focused title at the top.
- **No filters.** Saved, Watching and Watched are missing.
- Empty page: one sentence and a button. The spec adds popular titles below, and this wording: "Choose Add to Library on any title and
  it stays here."

### Detail

**Works:** the strongest page. Clear Play button, source named on its button, good text contrast, sensible empty states.

- **Quality strip** (5690-5705) looks like filters but cannot be focused. With one quality it only repeats the rows. It also drops a fourth
  quality without saying so (`take(3)`).
- Every row still begins "4K Dolby Vision" (5729). Once quality is a filter, lead with the sound and origin.
- The scroll bar (x 1810) runs over the focused row, which ends at 1816. Move it to x 1817 or end the rows at 1804.
- The cast line stops 9 px before the open source pane. Limit it to x 1101 while the pane is open.
- "This show has no episode metadata yet. Search again later." (6143): use "No episodes yet. Check again later."

### Settings

**Works:** five clear sections, focus starts on Playback, moving on the left changes the right at once.

- Values are part of the label ("Skip prompts: On"). Mockup `16` has a name, a sentence and a switch.
- Focus fills a 1344 px wide bar with Fire, the brightest thing in the app. The spec uses a ring here.
- The section title sits at x 480, y 168, far above its pane at 256, with nothing at the left beside it.
- The section column is 640 high for five rows; its lower half is empty.
- "Stream data by IntroDB and AniSkip" (7062): they supply **skip times**, not streams.
- "Nuvio 0.10.0" (7061) is typed in by hand; `app/Cargo.toml` says 0.0.0. Use one source.
- TorBox and Downloads still open as separate pages.

### Paused label (code)

- It shows the title, then source facts: "S3 E7 · Breaking Bad · 4K · Dolby Vision · Atmos · 9.8 GB". The spec wants what it *is*: "Breaking Bad
  S3 E7 · One Minute". Stats already hold the rest. Drop `view.facts` (2909-2912).
- Text sits directly on the video with nothing behind it (2915). On a bright scene it will be hard to read. Put it on `player_smoke`, like its
  neighbours; that also handles HDR, which it ignores now (2914).

### Leave dialog (code)

- Unreachable (defect 5). Once it opens, three more things need fixing:
  - It has no buttons, only "OK leaves · Back stays". One extra OK closes the app. Use two buttons, with **Stay** focused first.
  - The top bar is drawn after it (`screen.rs:1829`), so the bar stays bright and clickable.
  - Its Fire glow marks the whole card, not a choice.

### Back

**Works:** one stack replaced four flags. Detail returns to the right page and poster. Lower shelf, first shelf, bar: all as specified.

- Back on Home's bar goes back to the card, so pressing Back repeatedly loops forever (defect 5).
- Search forgets the key you left (`KEYBOARD-REDESIGN.md`, F8).
- Movies: Back from a filter returns to the grid, as specified.

## 4. Consistency gaps

| | Home | Movies, Series | Search | Library | Settings | Target |
|---|---|---|---|---|---|---|
| Ring | 4, on edge | 4, on edge | 4, 8 out | 5, 9 out | fill | **5, 8 out** |
| Title | on card, 38 | 50 at 178 | 50 at 178 | 54 at 172 | 50 at 168 | **50 at 178** |
| Grid top, pitch | | 348, 360 | 340, 360 | 232, 406 | | **348, 360** |
| Captions | none | name, facts | none | name, facts | | **none** |
| Poster corner | 28, 24, 22 | 22 | 22 | 22 | | **22** |
| Rest of the screen while the bar has focus | cream ring | Fire ring | none | Fire ring | none | **cream ring** |

Colour is mostly right: Fire is never tinted by artwork. Two exceptions to the spirit of it are the Fire caret in Search and the
Fire glow on the dialog.

## 5. In the spec, not built

| Item | State | Priority |
|---|---|---|
| Library filters: Saved, Watching, Watched | Nothing yet | High: Library is the only place for finished titles |
| OK on Keep watching: open or play (decision 1) | No setting | High: you decided this |
| Play key on Home and Detail | Only handled during playback | High: goes with the one above |
| Detail quality filters | Counts only, no focus | Medium |
| Started-title card: Resume, time left, progress | Nothing yet | Medium |
| More like this, and the page after a film | Nothing yet | Medium |
| Picture behind Movies, Series, Library | Nothing yet | Medium: measure on the TV first |
| Search before typing: past searches, popular | Nothing yet | Medium |
| Loading tiles in the final layout | Text instead | Medium |
| Clear searches | Needs stored searches | Low |
| Lamp flight between pages | Nothing yet | Last: needs frame times from the TV |

## 6. Suggested order

1. **Defects 1-5.** Small, separate changes with the largest effect. Add a test for each.
2. **Search focus** (6).
3. **Shared grid, poster and ring** (`COMPONENTS.md` steps 1-3). Fixes 7, 8, 9, 17 and 22, and moves Library to the new layout.
4. **Home details** (10-13).
5. **Dialog** (14 and the Leave dialog), then Settings (15, rows with switches, the Keep watching setting).
6. **Keyboard drawing** (`KEYBOARD-REDESIGN.md` steps 3-5).
7. Library filters, then Detail quality filters. Both use the same `Chip`.
8. More like this, pictures on browse pages, and the lamp flight.

## 7. Check afterwards

- [ ] Detail with a resume point: Start over, Left, Left lands on Resume
- [ ] Movies > Highly rated shows at least 30 titles
- [ ] Settings: Up from Playback reaches the bar, and Down returns
- [ ] Home: Back, Back asks; Back again stays; choosing Leave exits
- [ ] Only one Fire item on screen on every page, including while the bar or a filter has focus
- [ ] Magic Remote: each filter and the second row of Movies respond where they are drawn
- [ ] Pause on a bright scene: the label is readable from three metres
