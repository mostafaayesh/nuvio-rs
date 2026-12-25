# Nuvio UI: First Light, every screen after Home

Companion to `docs/REDESIGN.md`, which stays the authority for Home. This file covers the shell,
Detail, Movies/Series, Search, Library, Settings and all shared states. When it is built, the
sidebar and everything in `look.rs`/`screen.rs` that draws Cabin cards can be deleted.

| Mockup (`docs/mockups/`) | Shows |
|---|---|
| `firstlight-detail-movie.png` | Movie Detail as it opens |
| `firstlight-detail-sources.png` | Movie Detail, sources |
| `firstlight-detail-series-title.png` | Series Detail as it opens, sources still loading |
| `firstlight-detail-series.png` | Series Detail, episodes |
| `firstlight-browse.png` | Movies (Series is identical) |
| `firstlight-search.png` | Search, typing |
| `firstlight-library.png` | Library, focus in the file list |
| `firstlight-settings.png` | Settings, TorBox sign-in |
| `firstlight-states.png` | Component states |

Posters, backdrops, episode stills, titles, years, cast and synopses are real Cinemeta data.
**Illustrative only:** source facts and sizes, Library contents and progress, result counts, the
sign-in code and all clock times.

---

## 1. The three rules

1. **Colour is the thing Play acts on.** Exactly one title on screen is in full colour. Everything
   else is a Night Snow engraving.
2. **Fire is where the arrows are.** On words and rows, Fire marks focus. On artwork, the cream
   outline marks focus and a small Fire tick or bar sits by its caption.
3. **The ground rises.** Black ground cut by the ridge carries all text. Going deeper raises the
   ground over the picture; Back lowers it. Nothing floats, and no panel ever opens.

Rules 1 and 2 are separate on purpose. While typing in Search, the first result is in colour (Play
would play it) and Fire is on a letter. In Library, the item is in colour and Fire is on a file.

The ground is what makes Detail its own place: Home stands plates **on** the ridge, Detail climbs it.

**Banned:** pills, rounded corners, floating panels, gradients or scrims over artwork, gloss, glows,
red errors, spinners, toasts, on-screen Back buttons.

---

## 2. Foundations

### 2.1 Colour

| Token | Value | Use |
|---|---|---|
| Ground | `#000000` | All text sits on this |
| Cream | `#F4EBDD` | Titles, active word, artwork outline, QR background |
| Cream 2 | `#CBBDAC` | Metadata and body |
| Muted | `#8B7F73` | Resting words, hints. Nothing dimmer may carry information |
| Fire | `#FF9E3D` | Focus only |
| Rim | Snow T3 x 0.82 | Ridge line and 2px rules |
| Plate tones | Snow T0-T5 x 0.70 | Engraved posters and stills |
| Sky tones | Snow T0-T2 x 0.62 | Engraved backdrops |

### 2.2 Type

**Barlow Semi Condensed**, SIL Open Font License 1.1, two weights: **Bold** and **Medium**. It is a
DIN-style face that sets within a few percent of the width of the approved Bahnschrift mockups, so
measured layouts carry over. Barlow Condensed was rejected: too tight for body text at 10 feet.

| Role | Size / weight / tracking | Case |
|---|---|---|
| Detail title, search query, code | 76 Bold, +3 (code +10) | Upper |
| Secondary title | 52 Bold, +2.5 | Upper |
| Actions, Browse caption | 44 Bold, +2 | Upper |
| Settings list, words | 28-36 Bold, +2 | Upper |
| List rows | 30-34 Medium (Bold when focused) | As written |
| Metadata, body | 28 Medium, line step 38 | As written |
| Secondary body | 26 Medium, line step 36 | As written |
| Top bar, hints | 24 Bold, +2 to +3 | Upper |

- Minimum 24px. Maximum 79px: `FONT_SLOTS` is 80 on the TV build, so larger sizes are clamped.
- Titles that don't fit shrink in 2px steps to 70% of their size, then end in an ellipsis. They
  never wrap in a caption strip. On Detail only, a title may take two lines, growing upward and
  moving the ridge up with it.
- Clock times follow the TV's 12/24-hour setting.

**Bundling**

1. Add `pkg/appfont-display.ttf` (Medium) and `pkg/appfont-display-bold.ttf` (Bold), about 215 KB
   together. `xtask/src/ipk.rs` already ships every `appfont*.ttf`.
2. Append Barlow's copyright line to `pkg/OFL.txt`. A separate licence file would be dropped by
   `keep()` in `ipk.rs` unless it is added there.
3. In `crates/gfx/src/text.rs`, let the existing `bold: c_int` carry a face id: 0 Inter, 1 Inter Bold,
   2 Barlow Medium, 3 Barlow Bold. The texture cache already compares the raw value, so its keys stay
   correct. The places that test `bold != 0` (opening a font, shaped faces) and `run_weight`
   (`bold == 0`) must decode the id instead, or Barlow Medium will be treated as bold.
4. Barlow covers Latin, Latin Extended and Vietnamese but **not Greek or Cyrillic**. Those runs must
   fall to Inter at the matching weight, then continue down the existing CJK/Arabic/Hebrew/emoji
   chain. This is a new link between Barlow and the current base.
5. Extend the `fontcov` coverage tests to the two new files.

Until this lands, everything works in Inter with the shrink rule; no layout depends on Barlow.

### 2.3 Engraving change (applies to Home too)

Engrave from `0.5 * luminance + 0.5 * max(R,G,B)` instead of luminance alone. Red and blue titles
currently engrave as near-black. Title contrast measured in the mockup renderer:

| Poster | Luminance | Mixed |
|---|---|---|
| Die Hard | 1.43 | **3.52** |
| Spider-Man: Brand New Day | 1.85 | **2.97** |
| The Odyssey | 2.31 | 2.70 |
| Proxies | 6.31 | 4.37 |
| Dune: Part Two | 1.21 | 1.12 |

*Dune: Part Two* prints a pale title on a pale sun and cannot be rescued this way. The caption
carries it. Adaptive local contrast was tried and made almost no difference.

### 2.4 Geometry

- Safe area: 72px left and right, 48px bottom. Artwork may bleed; text may not.
- Art grid: 2px. Every engraved pixel, ridge step and engraved slide lands on it.
- Poster cell 240x360, episode cell 480x270, both edge to edge with a 2px black joint.
- Coordinates below are pixels at 1920x1080. **Text y values are baselines.**

---

## 3. Shell

### 3.1 Top bar (y 0-71)

`NUVIO` at x 72; words right-aligned to x 1848, baseline 46, 36px apart. States:

| State | Look |
|---|---|
| Resting | Muted |
| Active section | Cream with a 34x3 cream underline |
| Focused | Fire with a 48x4 Fire underline |

On Detail, the active word is the section the title was opened from.

- **Enter:** Up from the top row of any page. Focus lands on the *active* word, not the nearest.
- **Left/Right:** move between words, stopping at the ends. Moving does not switch pages.
- **OK:** go to that section. **Down or Back:** return to the exact item that was focused.

### 3.2 Remote map

| Key | Everywhere |
|---|---|
| Arrows | Move. Never leave the page, except Up into the top bar |
| OK | Open, choose or play the focused thing |
| Play (450, 19, 402; toggle 261) | Play the title that is in colour |
| Back | Undo exactly one step (3.3) |

`Key` has no Play variant today, so read `wcode` on `Key::Other`. Moving the Magic Remote pointer
over an item focuses it; click equals OK.

### 3.3 Back stack and focus identity

Focus is an identity, never an index:

```rust
enum FocusId {
    Bar(Section),
    Word(&'static str),      // filters, seasons, actions
    Title(String),           // Cinemeta id
    Episode(String),         // Cinemeta video id
    Source(u64),             // hash of url + filename
    Item(TorBoxItemKind, u64),
    File(u64),
    Key(char),
    Setting(&'static str),
}

struct Entry { route: Route, focus: FocusId, scroll: f32, column: usize }
```

- Opening Detail pushes. Raising the ground (sources, episodes) pushes. Back pops and restores the
  whole entry. This replaces the hard-coded `back()` in `torbox_ui.rs`.
- Choosing a section resets the stack to `[Home, section]`. Each section remembers its own focus,
  scroll and filter for the session.
- Back below the first row of a sheet first jumps to its top; Back again leaves the page.
- On Home, Back goes from a lower range to the previous one. From the first range it exits the app.
- **When content changes:** keep the focused id if it still exists. Otherwise take the nearest
  survivor in the same group. Focus never crosses groups by itself. New rows never take focus. This
  is the fix for focus jumping to the sidebar or to source 6 while streams load.
- Late results are dropped if their request generation is stale (`nav_gen` already does this).

### 3.4 Home additions

Down/Up switch ranges (Popular movies, Popular series, From your library). The strip dissolves in
160ms and each range keeps its own focused title. Up from the first range enters the top bar. The
library range is absent, not empty, when signed out.

### 3.5 Idle and burn-in

| Idle for | What happens |
|---|---|
| 2 min | Whole UI fades to 45% over 1s |
| 5 min | Lookout scene at 60%, no top bar or text. It shifts 2px every minute, within an 8px box |
| Any key | Wakes in 200ms. That key press only wakes; it does nothing else |

Never during playback, and not while a sign-in code is showing until that code expires. The TV's
own screensaver may take over first; leave it enabled.

---

## 4. Detail

One page with three ground heights. The picture slides up behind the rising ground, so the subject
stays in view.

| Pose | Ridge y, left to right | Picture shift | Picture |
|---|---|---|---|
| Title | 584 to 784 | 0 | Full colour |
| Episodes | 344 to 376 | -176 | Engraved; the focused still is in colour |
| Sources | 232 to 284 | -214 | Full colour (episode still for a series) |

The slope runs from x 860 to 1600: high on the left to carry text, low on the right for the picture.

### 4.1 Title pose

| Element | Position |
|---|---|
| Title | x 72, y 694, 76px |
| Meta: year, genres, runtime, rating, ends | y 748, 28px |
| Synopsis | x 72, first line y 806, width 940, 3 lines |
| Actions | x 72, y 976, 44px, 64px apart |
| Source line | x 72, y 1030, 26px |
| Director / cast | x 1290, y 912 / 952, width 558 |

- Series meta replaces runtime and ends with the season count.
- Missing fields disappear along with their separator. Never print "Unknown".
- Movie actions: `PLAY`, `SOURCES 14`. Series actions: `PLAY S1 E1`, `EPISODES 18`.
- **PLAY is focused on the first frame**, before metadata or sources arrive.
- Down from the actions does the same as OK on the second word.

### 4.2 The source line

It always says what PLAY is about to do.

| State | Text | PLAY |
|---|---|---|
| Looking | `Finding sources` | Enabled. OK arms it: `Starting when a source is found` |
| Found | `4K · Dolby Vision · Atmos · 18.4 GB` | Plays that source |
| In your TorBox | the facts, then `In your library` | Plays the cloud file |
| None | `No sources yet for this title` | Becomes `SEARCH AGAIN` |
| Addon failed | `Couldn't reach the stream addon` | Becomes `TRY AGAIN` |
| No addon set | `No stream addon set up` | Becomes `OPEN SETTINGS` |

Back disarms a pending start. While armed or starting, the ridge line fills with cream from left to
right only if real progress is known; otherwise the text alone reports state.

### 4.3 Sources pose

Rows start at y 424, 78px apart, seven visible. Then the list scrolls by whole rows.

| Column | x | Style |
|---|---|---|
| Resolution | 96 | 40 Bold |
| HDR format | 250 | 30 Medium |
| Audio | 560 | 30 Medium |
| Release type | 830 | 30 Medium |
| Languages | 1080 | 30 Medium |
| `PLAY USES THIS` | right edge 1640 | 24 Bold Muted, first row only |
| Size | right edge 1848 | 32 Bold |

The focused row gets a 4px Fire bar at x 72, Fire resolution and cream facts. Its raw filename shows
at y 1032 under a 2px rule, so nothing is hidden from people who want it. Focus starts on the source
PLAY would use. OK plays; Back lowers the ground.

**Facts** come from `behaviorHints.filename`, `videoSize` and `description`. A fact that isn't found
stays blank. Never guess one.

**Ranking**

1. Only playable entries count: a non-empty `url` and not a Comet Sync row (`stream_playable`).
   `SOURCES 14` is the playable count.
2. Codecs this TV can decode come before those it can't. Unknown sits between.
3. Resolution: 2160p, 1080p, 720p, other.
4. Dolby Vision, HDR10+, HDR10, SDR.
5. Atmos, then other surround, then stereo.
6. Then the addon's own order. Size never decides.

Parse stream entries one at a time: a malformed entry is skipped and logged, not fatal to the list.

### 4.4 Episodes pose

| Element | Position |
|---|---|
| Series title | x 72, y 460, 52px |
| Seasons | right-aligned to x 1848, y 460, 32px |
| Stills | y 504-773, four 480x270 cells |
| Episode number | x 72, y 856, 76px, Fire tick at y 874 |
| Episode title / meta / overview | x 136, y 856 / 906 / 962 (2 lines) |
| `7 OF 10` / `DOWN: SOURCES` | right edge 1848, y 856 / 906 |

- Left/Right moves through episodes and continues into the next season; the season word follows.
- Focus uses the second cell once there is room, so one earlier episode stays visible.
- Up goes to the seasons, where Left/Right switches season immediately. Down returns.
- OK plays the episode. Down shows its sources.
- Look up sources 400ms after focus rests, not on every step. The meta line gains the facts then.
- More than five seasons: show the active one with two either side and an arrow at each open end.
  Season 0 is called `SPECIALS` and goes last.
- Unaired episodes stay engraved even when focused, with the outline and `Airs 28 Dec`. OK does
  nothing except pulse that date once.
- `PLAY S1 E1` becomes the next unwatched episode once watch history exists. It does not yet. Until
  then remember the last episode started per series, which is one small file.

### 4.5 Artwork fallbacks

No backdrop: draw the lookout scene as the picture and stand the colour poster on the ridge at
x 1536. No episode still: use the engraved backdrop crop with the episode number on it.

---

## 5. Movies and Series

| Element | Position |
|---|---|
| List words `POPULAR FEATURED NEW` | x 72, y 112, 28px |
| Genre word | right edge 1848, y 112 |
| Contact sheet | y 136-989, eight columns of 240x360, uncropped |
| Caption strip | y 990-1079, title at x 96, y 1050, 44px |

Two full rows plus a cut third row, which is the cue that there is more below.

- **Lists map to real Cinemeta catalogs:** `top`, `imdbRating` (Cinemeta calls it Featured; it is
  *not* sorted by rating) and `year`.
- **`NEW` requires a year** and can't be combined with a genre. On NEW, the right-hand word becomes
  the year, for example `2026`.
- OK on the genre word replaces the sheet with the options as plain words, four columns, 40px, 64px
  row step, starting at y 220. Choosing one brings the sheet back filtered, on its first cell. The
  word then reads `ANIMATION`.
- Filters sit above the first row: Up from row one reaches them, Up again reaches the top bar.
- Down into a short last row takes its last cell. Left/Right stops at row ends; it doesn't wrap.
- Rows scroll in whole steps, keeping focus in the first or second full row.
- **Loading more:** pages hold about 50 titles. Request the next with `skip` when focus is two rows
  from the end. Drop duplicate ids. Stop when a page adds nothing new.
- Caption drops the rating, then genres, then runtime if the line is too long.

---

## 6. Search

**The one-line alphabet strip is replaced by a 10x4 letter grid.** A shortest-path simulation over
298 real Cinemeta titles, typing only until the title reached the first eight matches:

| Layout | Presses per character | Presses per title (mean) |
|---|---|---|
| One line of 37, wrapping | 10.8 | 33.6 |
| Two lines | 5.4 | 16.3 |
| QWERTY | 4.7 | 13.9 |
| **10x4 alphabetical, wrapping** | **4.1** | **12.2** |

People won't always take the shortest path, so expect higher absolute numbers; the order is what
matters. Most titles need about three letters.

| Element | Position |
|---|---|
| Results | y 72-431, eight 240x360 cells |
| Query | x 72, y 544, 76px, 4px cream caret |
| Letters | column centres x 96 + 120n, baselines 672, 776, 880, 984 |
| `SPACE` / `DELETE` | row three, centred on columns 7-8 / 9-10 |
| Lit result: title, meta, synopsis | x 1400, y 544 / 592 / 646, width 448 |
| `UP: 26 TITLES` | x 1400, y 984 |

- Query 250ms after the last letter, from two characters. No submit step. Movies and series are
  requested together and merged: titles starting with the query, then words starting with it, then
  the rest, keeping Cinemeta's order inside each group.
- The first result is always in colour, so Play works mid-word. The dim completion after the caret
  is that title's remainder. It is a hint, not a focus stop.
- Left/Right wraps within a row. Up from the first letter row enters the results; Down returns to
  the same letter. In the results the strip scrolls sideways through everything.
- Hold DELETE for 600ms to clear. A USB keyboard types directly.
- Old results stay until new ones arrive, then change by blue-noise dissolve. Never blank between.
- Back from results returns to the letters. Back from the letters leaves; the query is remembered.

| State | Results band |
|---|---|
| Empty | Last eight titles opened from search; on first use, Popular |
| Nothing found | Results fade to black. `NOTHING CALLED "DUNX"` at x 72, y 270, 44px |
| Offline | `COULDN'T SEARCH`, one line of help; retries on the next letter |

---

## 7. Library

Left half: a four-column contact sheet of TorBox items. Right half: the lit item's files.

| Element | Position |
|---|---|
| Filters `ALL READY DOWNLOADING FAILED`, with counts | x 72, y 112, 28px |
| Sheet | x 0-959, from y 136 |
| Item title / facts | x 1032, y 204 / 250 |
| Files | first baseline 330, 62px step, ten visible |
| Rule / actions | y 962 / 1022 |

- **OK** on a one-video item plays it. On a multi-file item, OK or Right enters the files.
- **Right** from column four enters the files; **Left** returns to the same poster.
- File rows show number, cleaned episode name and size. Samples and non-video files are hidden and
  counted: `10 files, 3 hidden`.
- A focused filter with a zero count is skipped. `FAILED` is absent when there are none.

**Finding artwork.** TorBox gives only a release name. Strip it to title, year and season, look it
up in Cinemeta and accept only a match on every title word plus the year when known. The rule in
`match_library` already works this way for the opposite direction. Cache matches by item id. An
unmatched item gets the typographic plate from `firstlight-states.png`. A wrong poster is worse than
none.

**Progress is the picture arriving.** A downloading plate shows that share of its grain, chosen by
blue noise, with the percentage in a black corner block. Never rely on the grain alone. Refresh
every 10s while something is downloading and the page is open, otherwise only on entry.

| State | Plate | Right half |
|---|---|---|
| Ready | Engraved; colour when lit | Files |
| Downloading | Partial grain, `62%` | `62% of 18.4 GB`; ridge line as progress |
| Failed | 12% grain, `FAILED` | The reason in plain words, `REMOVE` |
| Loading page | Flat T0 cells | Empty |
| Empty library | Lookout scene, page width | `NOTHING HERE YET`, `FIND SOMETHING` opens Search |
| Signed out | Lookout scene, window dark | `CONNECT TORBOX` opens sign-in |
| Offline | Last list, still usable | `COULDN'T REACH TORBOX`, time of the last list, `TRY AGAIN` |

**Remove** asks in place: `REMOVE FROM TORBOX?  KEEP  REMOVE`, focus on KEEP. After removal, focus
moves to the next item.

---

## 8. Settings and TorBox sign-in

The lookout scene fills y 72 to about 480 on this page. **The window is lit when TorBox is
connected and dark when it isn't.** Drawn once into a texture; two window variants.

| Element | Position |
|---|---|
| Sections | x 96, baselines 612 + 72n, 36px, 4px bar at x 72 |
| Content | x 560, first baseline 612 |
| QR | 370x370, right edge 1848, y 576, cream, 10px modules, 4-module quiet zone |

Moving through sections previews their content. Right or OK enters; Left or Back returns.
The section bar is cream when focus is in the content and Fire when focus is on the list.

### 8.1 TorBox states

| Status | Content |
|---|---|
| `SignedOut` | `CONNECT TORBOX`, "Play from your own cloud library.", `CONNECT` |
| `Starting` | `CONNECT TORBOX`, "Getting a code" |
| `Awaiting` | Mockup: QR, address, code, "Waiting for approval · 9:12 left", `NEW CODE`, `CANCEL` |
| `Checking` | "Approved. Loading your library", QR removed |
| `SignedIn` | `TORBOX CONNECTED`, email, plan, renewal date, downloaded total, `OPEN LIBRARY`, `SIGN OUT` |
| Code expired | `THAT CODE EXPIRED`, `NEW CODE` focused |
| Declined | `SIGN-IN WAS DECLINED`, `TRY AGAIN` |
| Key rejected | `TORBOX SIGNED THIS TV OUT`, `CONNECT` |
| Key not saved | Connected, plus "This TV couldn't save the sign-in. You'll need to connect again next time." |

- The QR holds `verification_url_complete` when TorBox supplies it, otherwise the friendly URL.
  `nuvio_ui::qr` already encodes it. The typed address is always shown as well.
- Opening the page while signed out does not request a code. OK on `CONNECT` does.
- On approval the window lights, over 400ms. That is the whole celebration.
- After sign-in, return to wherever the person came from (Library or Detail).
- `SIGN OUT` confirms in place with `STAY` focused, deletes the saved key and clears the library.
- **Key source** is one line under the account: `Signed in on this TV` or `Key set by this TV's
  setup`. A key from `NUVIO_TORBOX_API_KEY` returns at every start, so hide `SIGN OUT` for it. Never
  show any part of a key. There is no on-screen key entry.

### 8.2 Other sections

- **Stream addon:** name, host and `Working` or the failure in plain words; `TEST AGAIN`. Read-only,
  because typing a URL on a remote is not acceptable. The URL can contain a token: show the host only.
- **Screen:** dim after (1, 2, 5 min), reduce motion (on, off), clock (TV setting, 12h, 24h).
- **About:** version, licences, artwork and metadata credits.

---

## 9. Motion

| Motion | Time | Notes |
|---|---|---|
| Outline, tick, caption, word focus | 0 | Same frame as the key press |
| Artwork develop / revert | 220 / 120ms | Blue-noise threshold, as on Home |
| Sheet row scroll, episode slide | 160ms ease-out | Whole art pixels |
| Open Detail | 280ms | Below |
| Ground rise / fall | 240 / 200ms ease-out | Picture and text move with it |
| Page switch | 120ms out, 160ms in | Through black. Top bar stays still |
| Search results change | 160ms | Dissolve, only cells that changed |

**Opening Detail:** the poster holds its colour for the first 80ms while everything cold goes black.
The backdrop then develops from its engraving into colour as the ground settles into the title pose
and the poster dissolves. If the backdrop isn't ready, the ground and text arrive on time and the
picture develops later. Back reverses to the same poster, still in colour.

- A key press during any motion acts at once and the motion retargets from its current value.
- When a key is held, skip develop until focus rests for 80ms. Show the outline and caption only.
- **Reduce motion:** slides and ground moves become cuts; develops become 120ms fades.
- Always draw the final frame of every animation.

---

## 10. Loading and errors

- **Order of arrival:** ground and text, then flat T0 cells, then engravings, then colour. Layout
  never moves when something loads.
- No spinners. A page that takes over 400ms says what it is waiting for: `Loading movies`.
- Errors use one form: what happened (44px), what to do (28px), one focused action. No codes, no
  red. Technical detail goes to the log.
- If a list is already on screen, a failed refresh keeps it and adds one line in the caption strip.
- A failed poster becomes the typographic plate and retries once on the next visit.
- If playback fails, return to Detail with the sources raised, focus on the *next* source and
  `That source didn't play` in the header.

---

## 11. Rendering notes

**Textures** (RGBA, uncompressed):

| Asset | Size | Memory | Keep |
|---|---|---|---|
| Engraved poster | 120x180 | 86 KB | Visible rows plus one each side, about 40: 3.4 MB |
| Colour poster | 240x360 | 346 KB | Lit cell plus neighbours, about 5: 1.7 MB |
| Engraved still | 240x135 | 130 KB | 8: 1.0 MB |
| Colour still | 480x270 | 518 KB | 3: 1.6 MB |
| Colour backdrop | 1920x1080 | 8.3 MB | 1 |
| Engraved backdrop | 960x540 | 2.1 MB | 2 |

Budget 32 MB for GPU artwork with least-recently-used eviction. Today nothing is ever released, so
an endless sheet would grow without limit. Keep downloaded JPEGs in a disk cache capped at 100 MB
and drop decoded pixels from RAM after upload.

**Develop shader.** Add one fragment shader: cold texture, colour texture, 64x64 noise texture, and a
threshold. Home currently blends on the CPU and re-uploads each frame. That is tolerable for a
240x360 plate and not for a 1920x1080 backdrop. Until the shader exists, cross-fade the backdrop.

**Ridge.** One shared height function sampled at 960 columns. For each resting pose, bake a
960-pixel-wide strip with transparent sky, one art pixel of rim and black below; draw it at 2x
nearest, with a black rectangle underneath. During a ground move, rebuild the strip each frame from
interpolated heights (about 960x130 pixels). Measure that on the TV; if it costs too much, snap the
shape at the start and move it rigidly.

**Downloads.** Four at a time: focused item first, then visible, then the next row. Cancel or ignore
work for rows that have scrolled away. Posters load one at a time today, which won't fill a sheet.

---

## 12. Build order

Each step ships on its own and deletes something old.

| # | Step | Done when |
|---|---|---|
| 1 | **Navigation core and top bar:** `FocusId`, back stack, bar focus, Home ranges | Sections are reachable from the bar on every page. Focus never moves when data loads |
| 2 | **Font:** bundle Barlow, face ids, Inter fallback | Greek and Cyrillic titles still render; coverage tests pass |
| 3 | **Artwork store:** eviction, four workers, disk cache, mixed engraving, develop shader | 300 posters scrolled within budget |
| 4 | **Detail, movie:** title pose, source line, sources, tolerant parsing, ranking | PLAY works from the first frame; one bad entry doesn't empty the list |
| 5 | **Detail, series:** episodes, seasons, per-episode sources | Any episode can be played, not just the first |
| 6 | **Movies and Series** | Held Down stays smooth past 200 titles |
| 7 | **Search** | Results update while typing; Play works mid-word |
| 8 | **Settings and sign-in** | Every row in 8.1 can be reached in a test |
| 9 | **Library** | Downloading, failed, unmatched and multi-file items all display |
| 10 | **Idle, reduce motion, then delete** the sidebar, Cabin cards and `look.rs` leftovers | No Cabin colours remain in the app |

Ship steps 1 and 2 together. They make the old pages feel like the same app while the rest is built.

## 13. To prove on the TV

1. Near-black sky tones neither crush to black nor blotch.
2. Grain doesn't shimmer when a sheet scrolls.
3. From the sofa, people can name 10 of 12 engraved posters without captions.
4. 60fps with a direction held, on sheets and during the ground move.
5. Which audio and HDR formats this model really plays. Ranking step 2 depends on it.
6. Which key codes the Play button and pointer actually send.
7. Muted 24px text is readable at 10 feet.

## 14. Open decisions

1. **Watch history** isn't stored yet. Continue Watching and "next episode" need it. It is the most
   valuable feature missing from this design.
2. **Largest or safest source?** Ranking favours quality. On a slow connection a size limit in
   Settings would help. Left out until someone needs it.
3. **System keyboard or voice** for Search on webOS. The grid works without either.
