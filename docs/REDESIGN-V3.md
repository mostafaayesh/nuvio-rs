# Nuvio UI v3: Lamplight

You are in a fire lookout at dusk, looking out through glass, with one lamp lit.

This replaces the visual design in `REDESIGN.md` and `REDESIGN-SCREENS.md` (First Light) and every
Cabin/sidebar screen. Some behaviour from `REDESIGN-SCREENS.md` still applies; section 12 lists it.
Where the documents disagree, this one wins.

| Mockup (`docs/mockups/`) | Shows |
|---|---|
| `lamplight-home.png` | Home |
| `lamplight-detail-movie.png` | Movie, Play focused |
| `lamplight-detail-sources.png` | Movie, a source focused |
| `lamplight-detail-series.png` | Series, an episode focused |
| `lamplight-browse.png` | Movies (Series is identical) |
| `lamplight-browse-edge.png` | The card opening leftwards in the last columns |
| `lamplight-search.png` | Search, typing |
| `lamplight-library.png` | Library, a file focused |
| `lamplight-settings.png` | TorBox sign-in |
| `lamplight-states.png` | Palettes, card states, buttons, error, confirm |
| `lamplight-browse-morning.png`, `lamplight-settings-night.png` | The other two palettes |

Artwork, titles, ratings, episode names and synopses are real Cinemeta data. Source facts, file
sizes, Library contents, recent searches, the sign-in code and the time are illustrative.

---

## 1. The system in four parts

1. **One valley.** Every screen looks out on the same place: ridges, pines, the lookout, a low sun.
   It is printed in six inks with blue noise on a 2px grid. On Home and Detail the title's own
   backdrop becomes the sky, and sinks into the valley's mist through the same grain.
2. **One glass.** Everything you read or operate sits on smoked glass with rounded corners.
   The world is printed and crisp; the glass is smooth and soft. That contrast is the look.
3. **One card.** A title at rest is a poster. A title in focus opens into a card: poster, name,
   facts, synopsis, end time. The same card is used on Home, Movies, Series, Search and for episodes.
4. **One lamp.** Fire marks where the arrows are, and nothing else that can be operated. It is a ring
   around pictures and a solid fill on buttons, rows, keys and words. The lookout's lit window is the
   same light, and so is the small sun in the logo.

**Never:** a second accent colour, neon or coloured gradients, glass on glass on glass (two levels at
most), per-title UI palettes, dithered posters (except while downloading), pixel fonts, all-caps
labels, red errors, spinners, on-screen Back buttons.

---

## 2. Tokens

### 2.1 Inks

| Palette | T0 | T1 | T2 | T3 | T4 | T5 | Local time |
|---|---|---|---|---|---|---|---|
| **Dusk** (default) | `#1A0F1C` | `#3A1A2B` | `#6E2C39` | `#B5503F` | `#EC9152` | `#FFDDA6` | 11:00-21:00 |
| Night | `#0B1522` | `#13293A` | `#244A58` | `#487A7E` | `#93B8A8` | `#EAF0D2` | 21:00-05:00 |
| Morning | `#1B1C30` | `#343752` | `#646483` | `#A58A9A` | `#E4B29C` | `#FFE9CC` | 05:00-11:00 |

The valley prints in eleven steps: the six inks and the five OKLab midpoints between them. The
palette changes only when a page opens, never under someone's hands. Settings > Screen can fix it.

### 2.2 Interface colour

| Token | Value | Use |
|---|---|---|
| Cream | `#FFF3E2` | Titles, labels, active words, the "chosen" ring |
| Sand | `#EAD7C2` | Facts, synopsis, resting words |
| Dust | `#C6B19E` | Suggested letters only |
| Fire | `#FFAA4C` | Focus |
| Ink | `#21120E` | Text on Fire |
| Star | `#FFDDA6` | Rating star, warning icon |
| Lamp window | `#FFC87E` | The lookout's window |

### 2.3 Glass

For a pixel at height `v` (0 top, 1 bottom) of a pane:

```
smoke = 0.62*T0 + 0.38*T1                 dusk: #261322
body  = mix(frost, smoke, tint)
body  = mix(body, #FFF0DC, lift * (1-v)^1.4)
rim   = 1.6px inside edge, #FFF0DC, alpha 0.34 at the top falling to 0.07 at the bottom
```

`frost` is a prepared texture of the scene behind (section 9.1): blurred with a 30px sigma, saturation
raised 18%, and luminance soft-capped at 92/255. **The cap is what guarantees readable text over a
bright sky.** It carries about 3 levels of 2px blue noise, so the frosting is printed too.

| Pane | Tint | Lift | Radius | Shadow (blur / drop / alpha) |
|---|---|---|---|---|
| Top bar | 0.50 | 0.06 | 38 | 38 / 20 / 0.46 |
| Filter group, genre button | 0.50 | 0.08 | 37 | same |
| Sheet (Detail, Search, Library, Settings) | 0.54 | 0.10 | 40 | same |
| Open card | 0.54 | 0.09 | 28 | lamp glow |

Set into glass (no blur of their own, just a wash of `#FFF0DC`):

| Element | Wash | Radius |
|---|---|---|
| Row | 0.075 | 20-22 |
| Key | 0.075 | 24 |
| Resting button | 0.10 | half its height |
| Active word or row | 0.18-0.20 | half its height, or as the row |

Shadow colour is `#020509`. Nested corners stay concentric: inner radius = outer radius - inset.

### 2.4 Type

**National Park**, SIL Open Font License 1.1: a rounded face drawn from the routed wooden signs of US
national parks. It carries the setting without a pixel font or a costume, and it is soft where the
previous condensed capitals were hard. Two weights, **Medium (500)** and **Bold (700)**. Sentence
case everywhere.

| Role | Size | Weight |
|---|---|---|
| Movie title on Detail | 68 | Bold |
| Page title / search query | 64 / 60 | Bold |
| Series title / sheet title | 52 / 46-48 | Bold |
| Card title, keys | 38 | Bold |
| Section heading, Play, resolution | 32 | Bold |
| Rows, buttons, filters | 28-30 | Medium; Bold when focused or a label |
| Facts, synopsis on Detail | 28 | Medium, line step 38 |
| Top bar | 26 | Bold |
| Card facts and synopsis | 24 | Medium, line step 32 |

24px is the minimum. Titles shrink in 2px steps to 70%, then end in an ellipsis. Card titles may wrap
to two lines; the synopsis gives up lines to make room.

**Bundling.** Google Fonts supplies a variable file. Ship static instances instead so the text engine
needs no axis support. I generated both to check: 79 KB each, no `fvar` table.

- `pkg/appfont-display.ttf` (Medium) and `pkg/appfont-display-bold.ttf` (Bold). `xtask/src/ipk.rs`
  already ships `appfont*.ttf`. Add the copyright line to `pkg/OFL.txt`.
- `crates/gfx/src/text.rs` needs a face id carried in the existing `bold` value, exactly as described
  in `REDESIGN-SCREENS.md` 2.2, with National Park in place of Barlow.
- Coverage: Latin, nearly all of Latin Extended-A, Vietnamese. **No Greek or Cyrillic**, so those runs
  fall back to Inter at the matching weight.
- Default figures are proportional. Right-align sizes and the clock; never count digits in place.

### 2.5 Layout

- Safe area: x 96-1824, y 36-1032. Posters may bleed off the right and bottom edges to show there is
  more. Text may not.
- Poster 216x324, radius 24, column step 252 (36px gap), row step 360. Seven columns fill the safe
  width exactly.
- Open card 720x324, radius 28: the width of three posters and their gaps.
- Text y values below are baselines.

---

## 3. Focus and state

| Element | Resting | Active / chosen | Focused |
|---|---|---|---|
| Poster | Dusk grade | Full colour, 3px cream ring | Full colour, Fire ring, card opens |
| Word in a bar or filter | Sand, no shape | Cream on a light pill | Ink on a Fire pill |
| Button | Cream on a faint pill | - | Ink on a Fire pill |
| Row, key | Faint pane | Lighter pane, tick if it is a choice | Ink on Fire |

- **Dusk grade** for resting artwork: `c = luma + 0.70*(c - luma)`, then multiply by
  `(0.68, 0.735, 0.80)`, then add `(5, 9, 14)`. Still a real poster, just out of the lamplight.
- **Fire ring:** a 5px dark gap (T0 at 0.85), then 5px of Fire. The gap keeps the ring visible on
  orange artwork.
- **Glow:** 34px soft Fire shadow at 0.30, dropped 6px, under a dark contact shadow. Never larger. It
  is a lamp, not neon.
- Focus is always signalled three ways: colour, shape (ring, fill or an open card) and brightness.
- **Exactly one thing is on Fire.** If the top bar is focused, the page's card falls back to the
  cream ring, showing where Down will return.
- **The cream ring means "Play acts on this"** when the arrows are elsewhere: the first search result
  while typing, or the open item in Library.

---

## 4. Shell

### 4.1 Top bar

Glass at x 96, y 36, 1728x76. Logo at x 124, `Nuvio` 32px at x 188, baseline 85. Words centred, 54px
pills with 24px padding and 6px gaps. Clock right-aligned to x 1790.

Home, Movies, Series, Library, Search, Settings. On Detail the active word is the section the title
was opened from.

- **Up** from the top row of any page enters the bar on the *active* word.
- **Left/Right** move along the words and stop at the ends. Pages do not switch while moving.
- **OK** opens the section. **Down** or **Back** returns to the exact item that was focused.

### 4.2 Remote

| Key | Everywhere |
|---|---|
| Arrows | Move |
| OK | Open, choose or play the focused thing |
| Play | Play the title with the Fire or cream ring |
| Back | Undo one step |

Pointer hover focuses, click is OK.

### 4.3 Focus identity and Back

Use the `FocusId` and `Entry` design from `REDESIGN-SCREENS.md` 3.3 unchanged: focus is an identity,
never an index; Back pops a real stack; new content never takes focus.

---

## 5. Screens

### 5.1 Home

| Element | Position |
|---|---|
| Backdrop as the sky | Full bleed, cropped to the top; ground begins around y 540 |
| Row title | x 96, y 646, 32px |
| Open card | x 96, y 672 |
| Resting posters | From x 852, step 252 |
| Next row's name | x 134, y 1049, 28px, with a down arrow |

- The card slot is **always at the left and always open**. Left/Right slide the row through it, so the
  eye never has to hunt. Items already passed leave to the left. At the end of a row the right side
  runs empty.
- **Down/Up** change row; the new row rises into the same slot. Rows: Popular movies, Popular series.
  A Continue watching row goes first once watch history exists.
- **OK** opens Detail. The Play key plays.
- The name, ring and colour change on the key press. The backdrop follows 300ms after focus rests.

### 5.2 Detail: movie

Sheet at x 96, y 560, 1728x472. The picture above it is never covered.

| Element | Position |
|---|---|
| Title | x 140, y 648, 68px, up to 900 wide |
| Rating, year, genres, runtime, ends | x 140, y 701, 28px |
| Synopsis | x 140, y 752, 28px, 3 lines, 900 wide |
| Director and cast | x 140, y 882, 26px |
| Play | x 140, y 924, 72 high |
| What Play will use | Right of Play, two lines, 26 / 24px |
| Sources heading, count | x 1118 / right edge 1782, y 622 |
| Source rows | x 1112, y 646, 676x76, step 88, four visible |

- **Play is focused on the first frame**, before sources arrive.
- **Right** goes to the ticked source, **Left** returns to Play. The list scrolls by whole rows and
  the count becomes `2 of 14`.
- **OK on a source plays it** and moves the tick. The line beside Play always describes the ticked one.
- Source facts are parsed, never filenames. Missing facts leave their column blank.

| Sources | Line beside Play | Play |
|---|---|---|
| Looking | `Finding sources` | OK arms it: `Starting when a source is found`. Back disarms |
| Found | The facts, then `best match for this TV` | Plays |
| In TorBox already | The facts, then `in your library` | Plays the cloud file |
| None | `No sources yet` | Becomes `Search again` |
| Addon failed | `Couldn't reach the stream addon` | Becomes `Try again` |
| No addon | `No stream addon set up` | Becomes `Open settings` |

### 5.3 Detail: series

Sheet at x 96, y 500, 1728x532.

| Element | Position |
|---|---|
| Title / facts | x 136, y 572 / 616 |
| Seasons | Right-aligned to x 1784, y 538, 62 high. More than four scroll within 640px |
| Stills | y 656, 352x220, radius 22 |
| Open episode | x 516, 888x220: still, `7 · Course Correction`, date, runtime, ends, synopsis |
| Neighbour captions | y 918, 26px |
| Sources button, source line, position | y 934 / baseline 975 |

- The focused episode stays in the middle; Left/Right slide the others past. At the first and last
  episodes, the empty side stays empty.
- **OK plays the episode.** Up goes to seasons, Down to Sources.
- **Sources** swaps the stills for source rows inside the same sheet (four rows from y 640, full
  width, same columns). Back brings the episodes back.
- Opens on season 1 episode 1, or the next unwatched one once history exists. Unaired episodes show
  their date and can't be played.

### 5.4 Movies and Series

| Element | Position |
|---|---|
| Page title | x 96, y 218, 64px |
| Filter group | After the title, y 160, 74 high |
| Genre button | Right-aligned to x 1824, y 160 |
| Poster rows | y 268, 628, 988; seven columns |

- **The card opens over its two neighbours; nothing else moves.** The poster stays in its own cell.
  Columns 1-5 open to the right, 6-7 to the left (`lamplight-browse-edge.png`).
- **It opens only after focus rests for 180ms.** While moving, the poster just gets its ring and full
  colour, so covered neighbours are always visible when you pass through them. Left/Right move one
  poster at a time, whether or not a card is open.
- The first row focuses at y 268, all others at y 628. Rows scrolling above y 268 fade out over the
  scroll, so the header stays readable and in place. **Up** from the first row reaches the filters,
  then the bar.
- Filters are Popular, Featured and New, matching Cinemeta's catalogs. New filters by year, so the
  button reads `All years` there.
- The genre button opens a glass menu below it: 64px rows, ten visible, current one ticked.
- Load the next page when focus is two rows from the end.

### 5.5 Search

| Element | Position |
|---|---|
| Results | y 148: open card at x 96, posters from x 852 |
| Sheet | x 96, y 508, 1728x524 |
| Query | x 136, y 586, 60px; suggested ending in Dust |
| Keys | 10x4 from x 136, y 626; 94x82, 12px gaps |
| Recent | x 1240, y 626, four rows |

- **Results update on every letter.** The first is in the card with a cream ring; the Play key plays
  it mid-word. The suggested ending names that result. It is a hint, not a control.
- **Up** from the top key row enters the results. **Right** from the last column enters Recent. Keys
  wrap left to right within the grid only from the first column.
- In a simulation over 298 real titles this grid took about 12 key presses per title, against 34 for a
  single alphabet strip. A hardware keyboard types directly.
- Before the first letter, the strip shows Popular titles. No matches: `Nothing called "dunx"`, with the
  strip empty and focus left on the keys.

### 5.6 Library

| Element | Position |
|---|---|
| Page title, filters with counts | As Movies |
| Posters | Three columns from x 96, y 268 |
| Sheet | x 876, y 268, 948x764 |
| Item title / facts | x 916, y 338 / 380 |
| Files | x 904, y 412, 892x64, step 74, seven visible |
| Remove | Right-aligned to x 1796, y 948 |

- The sheet previews whichever item is focused. **OK** plays a single-video item, or enters the files.
  **Right** from the third column also enters them; **Left** returns to the same poster.
- **A download is the picture arriving.** The poster shows its percentage as blue-noise grain, always
  with the number as well.
- Failed items show the plain title card with `Failed`; the sheet gives the reason and `Remove`.
- `Remove` asks first, with `Keep` focused.
- Unmatched items use the title card. A wrong poster is worse than none.
- Empty: the valley with `Nothing here yet` and `Find something`, which opens Search. Signed out:
  `Connect TorBox`. Offline: keep the last list and say when it is from.

### 5.7 Settings

Section list: glass at x 96, y 268, 336x388. Content: glass at x 460, y 268, 1000 wide. **The right
third stays open so the lookout is visible. Its window is dark until TorBox is connected, then lights
over 400ms.** That is the entire celebration.

Sign-in: QR 370x370 at x 1042, y 316 with a 4-module quiet zone; address 34px; code in eight tiles;
time left as text and a bar; `New code` and `Cancel`.

States, wording rules and the other sections are in `REDESIGN-SCREENS.md` 8.1-8.2, in sentence case.

---

## 6. Loading, errors, confirmation

- Order: valley, glass and text first; then empty panes at final size; then posters fade in over
  160ms. **Layout never moves when something loads.**
- After 400ms a page says what it is waiting for: `Loading movies`. No spinner, no shimmer.
- A poster that fails becomes the title card. Retry once on the next visit.
- One error form: icon, what happened (40px), what to do (28px), one focused action. If a list is
  already showing, keep it and put one line under the page title instead.
- Confirmations use the same pane, with the safe choice focused.

---

## 7. Motion

| Motion | Time |
|---|---|
| Ring, fill, colour, name | 0: same frame as the key press |
| Focus moving between words, rows, keys | The Fire shape slides, 120ms ease-out |
| Card opens / closes | 180 / 120ms: glass wipes out from the poster, text fades in for the last 80ms |
| Row slide, sheet scroll | 180ms ease-out, retargets from where it is |
| Backdrop change | After 300ms rest: develops through blue noise, 450ms |
| Open Detail | 320ms: sheet rises 80px and fades in, row sinks and fades, backdrop stays put |
| Page change | 200ms: valley pans sideways by 48px, glass cross-fades |

- Opening Detail from Home keeps the same backdrop, so it feels like leaning towards the window.
- When a key is held, skip card opening and backdrops until it is released.
- Pan the valley in whole 2px steps.
- **Reduce motion:** everything becomes a 120ms fade.
- Always draw the final frame.

---

## 8. OLED and idle

- The ground is T0, not black. It is dim (under 1% luminance) and lets the glass have an edge. If the
  panel shows it as grey in a dark room, darken T0 towards `#120A14` before changing anything else.
- **2 minutes idle:** everything dims to 45% over 2s.
- **5 minutes:** glass and posters fade away and leave the valley at 40%, panning 2px every 2s with the
  sun or moon drifting. The clock moves to a new position each minute. Any key wakes it without acting.
- Shift the top bar by up to 2px every few minutes to spread wear.

---

## 9. Rendering

### 9.1 Glass without per-frame blur

**Never blur the live screen.** The engine's own notes record 9.54 ms for a full-screen blur chain and
3.43 ms for a 630x790 region on the development TV; that is too much of a 16.7 ms frame. Not needed
either, because what sits behind the glass only changes when the backdrop does.

1. When a scene is ready, a worker shrinks it to 240x135, blurs, applies the saturation and cap, and
   uploads one small texture (130 KB).
2. Every pane samples that texture at its own screen position. A pane costs one textured quad however
   strong the frost looks.
3. During a backdrop change, cross-fade the old and new frost with the same timing.
4. **Card over posters (Movies, Series):** first draw the two covered posters' 27x41 thumbnails,
   blurred, into the card's shape, then the smoke. If that is too costly, use the valley's frost. The
   difference is slight.

**Fallback ladder** if the TV misses 60fps: drop the thumbnails under cards, then shadows under resting
posters, then the noise in the frost. Last resort: a flat `smoke` fill at 0.88 with the same rim. Shape,
rim, focus and type all survive, so it still looks like Lamplight.

### 9.2 What exists and what is new

| Need | In `crates/gfx/src/gfx.rs` |
|---|---|
| Rounded fill with a top-lit rim | `draw_rrect_sheened` (has rim width, colour and top weight) |
| Shadow under translucent panes | `draw_shadow` with a non-negative `cut`, so no ink shows through the glass |
| Rounded artwork | The existing image program |
| Springs | `spring`, `spring_zeta` |
| **New:** `pane` shader | Rounded shape, frost sampled by screen position, smoke, lift, rim |
| **New:** `grade` value on the image shader | 0 = full colour, 1 = dusk grade. No second copy of any poster |
| **New:** `develop` shader | Two textures, 64x64 noise, threshold. Used for backdrops and downloads |

The live-blur and frozen-glass paths already in the engine are heavier than this needs.

### 9.3 The valley

- Draw it once per palette on a worker at 960x540 and show it at 2x with nearest filtering. Add 48 art
  pixels of width for the pan.
- For Home and Detail, the ground is a separate RGBA layer: ridges, pines, lookout and the grain that
  sinks the picture into mist. **It is the same for every title**, so changing title only changes the
  backdrop behind it.
- The lookout's lit and dark windows are a small separate quad.
- Port the drawing from `glass_design/lamplight.py` and `kit.py`, or bake the finished layers to PNG
  and ship them. **Start with baked PNGs**: smaller risk, and identical to the approved mockups.

### 9.4 Memory

| Asset | Size | Count | Total |
|---|---|---|---|
| Poster 216x324 | 280 KB | 35: visible rows plus one each side | 9.8 MB |
| Episode still 352x220 | 310 KB | 6 | 1.9 MB |
| Backdrop 1280x720 | 3.7 MB | 2 | 7.4 MB |
| Valley and ground layers | 2.1-2.3 MB | 2 | 4.4 MB |
| Frost 240x135 | 130 KB | 2 | 0.3 MB |

About 24 MB; cap artwork at 32 MB with least-recently-used eviction. Nothing is released today, so this
is required before an endless sheet. Download four at a time, focused item first. Upload at most one
large texture per frame, because the engine's notes record long stalls from bigger bursts.

### 9.5 Contrast

Measured on rendered pixels, against the lightest and darkest 3% behind each string:

| Palette | Lowest | Where |
|---|---|---|
| Dusk | 5.9 | Active word in the top bar |
| Night | 5.8 | Same |
| Morning | 4.8 | Suggested letter in Search, 60px |

These come from the mockup renderer with the artwork shown. Recheck with a white backdrop in the app.

---

## 10. Migration

**From the Home slice (`app/src/firstlight.rs`):** keep `blue_noise`, downloading and decoding, the
delayed backdrop with interruption handling, the runtime/`Ends` caption logic and final-frame drawing.
Remove `engrave`, `night_plate`, `night_sky`, the terrain strip, the five centred plates and
`compose_develop`.

**Old screens:** delete `look.rs` cards and the sidebar once Settings and Library have moved. Until
then, draw the new bar and valley behind the old pages so there is never a sidebar beside new glass.

## 11. Build order

1. **Kit:** fonts, `pane` shader, frost, baked valley, top bar, `FocusId`, back stack. Show it on the TV
   with one static sheet and check section 13 before going further.
2. **Home** with the open card and `grade`. Remove First Light.
3. **Detail**, movie then series. Skip malformed source entries instead of failing the whole list.
4. **Movies and Series** with texture eviction, then **Search**, which reuses the card and strip.
5. **Settings and sign-in**, then **Library**.
6. **Idle, reduce motion, Morning and Night**, then delete the old screens.

## 12. Still valid in `REDESIGN-SCREENS.md`

2.2 bundling steps (font name aside), 3.2 key codes, 3.3 focus identity and Back, 5 catalog limits, 7
artwork matching, 8.1-8.2 TorBox and settings states, and the playback-failure rule in 10. Read any
capitals there as sentence case. Everything visual in it is replaced.

## 13. To prove on the TV

1. Glass: do the rim and lift read from the sofa, or does near-black smoke turn into a flat slab? If so,
   raise lift before lowering tint.
2. Banding in the frost and in the glow.
3. Whether the 2px grain shimmers while the valley pans, with TV sharpening on.
4. 60fps with a key held on Movies, the densest screen, on the Mali-G57.
5. Whether a card opening over neighbours feels helpful or in the way. If it is in the way, raise the
   rest time to 300ms before changing the layout.

## 14. Open questions

- **Watch history:** needed for Continue watching, next episode and resume. The app stores none today.
- **Formats:** which HDR and audio formats this TV plays decides what `best match for this TV` means.
- **Title logos:** Cinemeta often has them. They stay out for now because their colours and shapes would
  break the shared type.
- **Faces and the crop:** backdrops are cropped to the top. Some titles will lose a face behind the bar
  or the ground. A per-title offset could come later.
