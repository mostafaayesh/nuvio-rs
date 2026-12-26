# Detail redesign: movies, series, episodes and sources

Status: **implemented on the host simulator (2026-12-26)**; see section 15 for the delivered state and
open TV checks. Mockups are `docs/mockups/detail-*.png`, drawn by `docs/mockups/make_detail_mockups.py`.
Line numbers in the sections below refer to the tree of 25 December 2026 before implementation.

## 1. The idea

**The picture says what it is. The sheet does the work.**

- The title's own logo stands on its backdrop, with one line of facts under it.
- The glass sheet below holds only what you act on: the story and sources for a film, or seasons and
  episodes for a series.
- **Play is always at the bottom left, and the words beside it always say exactly what it will do.**

Two colours carry all selection, on every part of the screen:

| Mark | Meaning |
|---|---|
| **Fire** (orange fill, or orange ring around a picture) | Where the remote is. Exactly one at a time. |
| **Cream** (3 px cream outline and tick on a source, 5 px cream ring on an episode) | What Play will use. |

"Best match" is neither. It is a plain label on source 1, and stays there when you choose another.

What this fixes:

| Today | New |
|---|---|
| Three episode cards, one flat list across all seasons | Season tabs, five episode stills at a time |
| Specials come first, because Cinemeta lists season 0 first | Specials is the last tab |
| Moving through sources silently changes what Play uses | Moving only looks. OK plays that source and makes it your pick |
| Sources take 40% of a series page | One button on the series page, opening the full list |
| `4K / SDR / DD+` columns | "4K Dolby Vision" over "Dolby Atmos · Blu-ray remux" |
| Title typed in National Park inside the sheet | Official logo on the picture, typed title as fallback |
| 22 and 23 px text | Nothing under 24 px |

## 2. Mockup map

| File | Shows | Fire is on |
|---|---|---|
| `detail-movie.png` | Film, just opened | Play |
| `detail-movie-source.png` | Browsing sources. Best match still set for Play | Source 3 |
| `detail-movie-picked.png` | Back from playing source 4: "Your pick", Resume, Start over | Resume |
| `detail-movie-plain-title.png` | No backdrop, no logo, long name, missing sizes, unlabelled source | Play |
| `detail-series.png` | Season 3, scrolled to episode 7, watched and part-watched episodes | Episode 7 |
| `detail-series-play.png` | Same page, focus on Play. Compare the ring colour on episode 7 | Resume |
| `detail-series-seasons.png` | Looking at season 4 while Play still means S3 E7 | Season 4 |
| `detail-series-long.png` | 38 seasons, windowed tabs, sources still loading | Episode 11 |
| `detail-series-sources.png` | The episode's source list | Source 4 |
| `detail-sources-loading.png` | Play pressed before any source arrived | Play |
| `detail-sources-empty.png` | Nothing playable | Search again |
| `detail-sources-error.png` | Addon unreachable | Try again |
| `detail-states.png` | Every tile, tab, button and source state side by side | n/a |

Titles, episode names, dates and synopses are real Cinemeta data. Sources, sizes, times and progress are
invented. The script downloads art to a temp folder and stores none in the repository.

## 3. Layout (1920 x 1080)

`x` runs 96..1824. Text inside the sheet runs 136..1784. Text positions are centre lines, for `text_vcenter`.

### Shell, both kinds

| Part | Rect or position | Style |
|---|---|---|
| Backdrop | 0, 0, 1920 x 560, uv `[0, 0.040, 1, 0.5585]` | Aspect-true, see 3.1 |
| Dissolve | 0, 442, 1920 x 120 | Existing texture |
| Title corner | `grad4` 0, 170, 1180 x 390 | Ground colour, alpha 0.96 at the lower left, 0 at the other corners |
| Ground carry | `rect` 0, 560, 1920 x 300 | Ground colour, alpha 1 to 0. Removes the hard edge under the picture |
| Top bar | 96, 36, 1728 x 76 | Unchanged. Draw it after the hero |
| Logo box | left 136, bottom 438, at most 420 x 150 | Section 4 |
| Typed title | left 136, last line centred on 412, at most 720 wide | Bold 68 down to 48, then three lines at 48, 56 apart |
| Facts | centre 478 | Star icon 28, rating bold 28 CREAM, rest medium 28 SAND |
| Sheet | 96, 524, 1728 x 508, radius 32 | `glass` recipe with alpha 0.80 top, 0.88 bottom |
| Play | 136, 940, at least 200 x 68, radius 34 | Icon 34, bold 30. Width is label + 112 |
| Start over | 16 after Play, 68 x 68 | Restart icon 36. Only when there is something to resume |
| Play words | 32 after the last button, centres 960 and 993 | Bold 28 CREAM, medium 26 SAND |

Ground is `[0.075, 0.042, 0.082]`, the colour baked into the dissolve texture.

The sheet is less transparent than other panes (0.62 / 0.74) because it carries small text over the lower
edge of the picture. Give `glass_impl` an alpha pair, or add a `sheet_glass` wrapper. Drop the extra `rring`.

### 3.1 Backdrop crop: decide this together with Home

Both current screens stretch the picture vertically. Home shows 0.478 of the height over 624 px; the true
figure is 0.578. Detail shows 0.444 over 564 px; the true figure is 0.522. Faces come out about 20% too tall.

`BRAND-TRANSITIONS.md` rightly asks Home and Detail to crop alike so the picture never jumps, but its
proposed window keeps the stretch. Use these instead, **changed in the same commit**:

- Detail: `[0, 0.040, 1, 0.5585]` over 560
- Home: `[0, 0.040, 1, 0.6178]` over 624

If Home must stay as it is, Detail should copy Home's scale until both can move.

### Film sheet

| Part | Position | Style |
|---|---|---|
| Synopsis | 136, first line 572, 900 wide, 42 apart, 5 lines at most | Medium 30, CREAM 0.94 |
| Genre, Director, Cast | 26 below the synopsis block, 40 apart | Label medium 26 SAND at 136, value bold 26 CREAM at 266, 770 wide |
| Sources | right column, 1104..1784 | Section 7 |

Omit a credit row when its data is missing. Rows close up.

### Series sheet

| Part | Position | Style |
|---|---|---|
| Season tabs | centre 572, height 56, radius 28, 8 apart | 28 px. At least 64 wide, label + 40 |
| Right-hand note | right edge 1784, centre 572 | Medium 26 SAND: "Episode 7 of 13", or "13 episodes · 2011" on the tabs |
| Episode tiles | 136 + 334n, 622, 312 x 176, radius 18, five visible | Section 5 |
| Heading | centre 832 | Episode name bold 32, date and length medium 26 SAND |
| Overview | centres 869 and 903, 1648 wide, two lines | Medium 26 SAND |
| Sources button | 1264, 940, 520 x 68, radius 34 | Picture bold 26 over reason medium 24; count bold 26; chevron |

## 4. Title logo

Detail only. Home, Search and cards keep the typed title.

**Source.** `meta.logo` when present and non-empty. Do not guess a URL when it is missing. `Meta.logo` is
already parsed, but `queue_detail_art` currently drops it (`logo: None`).

**On the worker thread, in this order:**

1. `fetch_bytes`, which already caches and limits to 6 MB.
2. `nuvio_gfx::img::img_decode_owned`. It handles PNG and WebP and already enforces decode limits.
3. Reject if every pixel is opaque. That is a poster or a white box, not a logo.
4. Trim to pixels with alpha above 24. Metahub logos are 800 x 310 with wide, uneven margins, so without this
   the left edges never line up. Reject if what remains is under 40 x 12.
5. Scale to fit 420 x 150, never up. Scale with alpha premultiplied, then divide it back out, because
   `Painter::tex` expects straight alpha. Skipping this leaves dark fringes.
6. If the logo is too dark to read (80th percentile luminance of its solid pixels under 0.12), recolour it
   CREAM and keep its alpha.

**Draw** 1:1 at whole pixels, left 136, bottom 438.

**Memory.** At most 420 x 150 x 4 = 252 KB. Keep 4, least recently used out first: 1 MB.

**The title is never blank.** Draw the typed title whenever a logo texture is not ready to draw: missing URL,
HTTP error, bad decode, rejected, evicted or still loading. To avoid a flash of typed text on a warm cache,
wait up to 250 ms while the logo is pending, then show the text. If the logo arrives later, cross-fade over
`STEP_MS` (160). Record failures in a `failed_logos` set, cleared when the title is opened again.

**Limit.** 420 px was chosen from the art: at 560 the Dune logo ran across a face. A backdrop with a face at
the far lower left will still sit behind the logo, as any fixed position would.

## 5. Series

### Seasons

- One tab per season that has episodes, in number order. Season 0 becomes "Specials", last.
- Left and Right change the season at once. The rail shows the new season; stills load after 200 ms of rest.
- **Changing season does not change what Play does.** Play still says "S3 E7" until you go down and land on
  an episode. This makes looking around safe.
- With the tabs focused, the lines under the rail describe the season: "Season 4", "None watched" or
  "6 of 13 watched", then the show's synopsis. Cinemeta has no season synopsis.
- Too many to fit: show as many as fit around the current one, up to x 1420, with a chevron at each end that
  has more. Tabs are not wrapped into rows.
- One season only: draw its name as plain text and skip the zone.
- "5 seasons" in the facts line leaves out Specials.

### Episodes

Five tiles. With `sel` the position in the season and `n` its length, the first tile shown is
`clamp(sel - 2, 0, max(0, n - 5))`. The focused episode sits in the middle except at the ends.

Fifty or more episodes: hold Left or Right. After eight `Edge::Repeat` steps, move five at a time. "Episode 31
of 62" keeps your place. Movement stops at each end and does not spill into the next season.

| State | Look |
|---|---|
| Resting | Still tinted 0.74, 0.78, 0.84. Number bold 26, name medium 24, over a dark foot |
| Focused | Full colour, 5 px dark gap, 5 px Fire ring, soft glow |
| Play uses this | Full colour, same ring in CREAM, no glow |
| Part watched | 6 px bar in the foot: CREAM on CREAM 0.30 |
| Watched | Dimmer still (0.56, 0.60, 0.66), cream tick at the top right |
| No picture | Glass tile with the number at 64 px, CREAM 0.34. Decorative: the caption repeats it |
| Not out yet | As above, with an "Airs January 4" pill |

Landing on an episode makes it Play's episode. The existing 350 ms debounce in `preview_episode` already does
this, and clears the old sources immediately so Play cannot start the wrong one.

**OK on an episode plays it**, resuming if it was part watched. If sources are still loading it queues, as Play
does. Today OK only moves focus to Play, which costs an extra press every time. OK on an episode that is not
out yet does nothing.

### Which episode is selected on opening

1. The most recently watched episode, if unfinished.
2. Otherwise the next one after it that is out, crossing into the next season.
3. Otherwise the first regular episode, then the first special.

Each season remembers its last focused episode while the page is open. A season not visited yet starts at its
first unwatched episode, else its first.

### Heading details

- Date is "May 3, 2010". Length is `meta.runtime`, a show average, because Cinemeta has no episode length.
- **Hide a date earlier than the show's own first release.** Cinemeta has these: The Office S5 E22 is dated
  January 2001, four years before the show began.
- No overview: show the name and date only. Do not substitute the show's synopsis.
- No name: "Episode 7".

## 6. Play and its words

| Situation | Button | First line | Second line |
|---|---|---|---|
| Film, ready | Play | Best match, 4K Dolby Vision | Ends 11:54 |
| Film, you chose a source | Play | Your pick, 4K HDR10 | Ends 11:54 |
| Part watched | Resume + Start over | Your pick, 4K HDR10 | 1h 12m left · Ends 10:19 |
| Episode | Play or Resume | S3 E7 · 24m left | Ends 9:31 |
| Loading | Play | Finding sources | |
| Loading, Play pressed | Play | Starting when a source is found | Back cancels |
| Nothing found | Search again | Nothing to play yet | |
| Addon failed | Try again | No sources loaded | |
| No addon set up | Open Settings | No stream addon set up | |
| Playback failed | Play | Alert icon, "That source didn't start" | Try another source |
| Not out yet | Play, at 0.34, not focusable | Airs January 4 | |

"Ends" uses the time left, not the full length. On the series page the source is named in the Sources button,
so the words beside Play name the episode instead.

After a playback failure, focus returns to Play and the pick is kept. The error clears on the next move to
another source or episode. Do not jump to the next source automatically.

## 7. Sources

### Where

- **Film:** always visible in the right column.
- **Series:** the Sources button opens a second state of the same sheet: the episode on the left, the same
  list in the same place on the right. The hero, logo, sheet and Play do not move. Episodes and sources each
  need the full width, so they take turns.

### The list

Heading "Sources" bold 32 at 1104, 570. Count medium 26 at the right: "10 found", or "3 of 10" while focused.
Five rows of 680 x 74, radius 22, first at y 604, 83 apart. More than five adds a 6 px position bar at
x 1800. Scroll only when focus would leave the window.

A row, left to right:

| Part | Position | Style |
|---|---|---|
| Mark | centre x + 34 | Cream disc and tick when Play uses it; play icon when focused |
| Picture | x + 68, y + 24 | Bold 28: "4K Dolby Vision", "1080p" |
| Sound and origin | x + 68, y + 53 | Medium 24: "Dolby Atmos · Blu-ray remux" |
| Size | right edge x + 656 | Bold 28 |
| Best match | under the size | Bold 24, first row only |

A focused row is solid Fire with INK text.

### Words

| Fact | Shown as |
|---|---|
| Dolby Vision, HDR10+, HDR10, HLG | As written, after the resolution |
| SDR | **Nothing.** Today "SDR" only means no HDR tag was found, which is a guess |
| Atmos | Dolby Atmos |
| TrueHD, DTS, DTS-HD, AAC | As written |
| DD+ | Dolby Digital Plus |
| 7.1, 5.1 | After the format, when the release says so. Not when followed by GB |
| remux, BluRay/BDRip, WEB/WEB-DL/WEBRip, HDTV, CAM/TS | Blu-ray remux, Blu-ray, Web, TV, Cinema recording |
| No size, 0 or -1 | Leave the space empty. Never "0 MB" or "Unknown" |
| Only one line of facts | Centre it in the row |
| Nothing recognised | "Unlabelled source", with the release name below, dots turned to spaces, cut with "…" |

### Order and "Best match"

Keep the current order: resolution, HDR, sound, then known size. Row 1 is Best match. Two changes:

- Rank cinema recordings last whatever their resolution. Today a 1080p CAM beats a 720p Blu-ray.
- Break ties by larger size. Today ties keep the addon's order.

The ranking knows nothing about this television, so the present line "best match for this TV" is not true.
Say "Best match" only.

**No sort or filter controls.** The list holds at most 20, already ordered best first with duplicates removed.
A filter bar would cost a focus zone on every visit to save a few presses occasionally.

### Your pick

- OK on a source plays it and makes it the pick. Back on this screen, it has the tick and Play says "Your pick".
- Moving over sources changes nothing.
- The pick lasts until the page closes or the episode changes.
- To return to the best match, press OK on row 1.
- Worth adding later: carry a pick to the next episode when a source has the same `behavior_hints.binge_group`.

### States

| State | List area | Mockup |
|---|---|---|
| Loading | "Finding sources" in the first of five fading blank rows. No spinner, no animation | `sources-loading` |
| Empty | "No sources yet" and one plain sentence | `sources-empty` |
| Error | Alert icon, "Couldn't reach the stream addon", what to do | `sources-error` |
| No addon | "No stream addon set up", "Add one in Settings" | as empty |

The button that fixes the problem is Play itself, already focused. In these states the list takes no focus.
On the series page the Sources button shows the same words ("Finding sources / for S31 E11") and does not open
until there is a list.

## 8. Remote

### Film

| Focus | Up | Down | Left | Right | OK | Back |
|---|---|---|---|---|---|---|
| Play | Top bar | Sources | stay | Start over, else Sources | Play | Cancel a queued start, else leave |
| Start over | Top bar | Sources | Play | Sources | Play from 0:00 | Play |
| Sources | Previous; from the first, top bar | Next | Play | stay | Play this one | Play |

### Series

| Focus | Up | Down | Left | Right | OK | Back |
|---|---|---|---|---|---|---|
| Season tabs | Top bar | Episodes | Previous | Next | Episodes | Play |
| Episodes | Tabs, else top bar | Play | Previous | Next | Play it | Play |
| Play | Episodes | stay | stay | Start over, else Sources button | Play | Cancel a queued start, else leave |
| Start over | Episodes | stay | Play | Sources button | Play from 0:00 | Play |
| Sources button | Episodes | stay | Start over, else Play | Open list | Open list | Play |
| Source list | Previous, stops at first | Next | Play | stay | Play this one | Close list, focus Sources button |

In the open list state, Right from Play or Start over returns to the list, Up from Play does nothing, and Back
always closes the list first.

Rules:

- Opening a title puts focus on Play. Opening then pressing OK is the shortest route to watching.
- **Back is never more than three presses from leaving**, and always passes through Play.
- Up and Down leave a zone only on a fresh press, not `Edge::Repeat`. Holding Up in the list stops at the top.
- Entering the source list lands on the source Play would use.
- Entering Episodes lands on that season's remembered episode.
- Coming down from the top bar returns to the zone you left.
- After playback, focus is on Play with progress updated. A finished episode moves the selection to the next.
- Late data never moves focus. The one exception: if the focused source list is replaced, focus goes to Play.

### Pointer

`handle_pointer` does nothing on Detail today except in the top bar. Add
`State::pointer_detail(shared, x, y) -> Option<DetailHit>`, using the same rect functions as the drawing. Motion
moves focus without starting season or episode lookups; click does what OK does. Season chevrons move one season.

## 9. Motion

All from `app/src/motion.rs`. Nothing loops, so the screen goes idle.

| Change | Motion |
|---|---|
| Open the page | As `BRAND-TRANSITIONS.md`: sheet rises `RISE` over `PAGE_MS` (200) |
| Focus moves | Fire ring appears at once; old one fades over `LEAVE_MS` (90) |
| Rail or list scrolls | Slides one step over `STEP_MS` (160), clipped with `Painter::clip`. While a key is held, no slide |
| Season changes | New rail fades in over `STEP_MS`. No sideways slide |
| Source list opens or closes | Sheet contents cross-fade over `PAGE_MS`. Sheet, hero and Play stay |
| Still or logo arrives | Fades in over `STEP_MS` |

Clip the rail to 96, 604, 1728 x 212 so the 10 px rings are not cut.

## 10. Cost

| Item | Limit | Memory |
|---|---|---|
| Episode stills, 312 x 176 RGBA | 15, three windows, least recently used out | 3.2 MB |
| Logos | 4 | 1.0 MB at most |

- Stills are one texture each. The dim states are draw tints, not second copies.
- Fetch the five visible stills first, then the next two in the direction of travel. One worker, and drop
  queued stills when the season changes. Source images are 780 x 439, about 65 KB.
- No new shaders, blur or full-screen passes. New per frame: one `grad4`, one 300 px gradient, five textured
  quads with a gradient each, and at most one glow.
- **Stop copying the title every frame.** `draw_detail` and `step_detail_key` both clone the whole `Meta`. The
  Simpsons is 890 episodes and 650 KB of JSON. Put it in an `Arc<Meta>`.
- Parse stream facts once when sources land. Today `stream_facts` runs for every visible row on every frame.
- Cache wrapped text by title, episode and width. `wrap_lines` measures word by word.

These are estimates. Measure frame time on the television on a long show before and after.

## 11. Implementation

### `crates/data`

No change required. `Meta.logo`, `Video.thumbnail`, `Video.overview` and `binge_group` are already parsed.

### `app/src/torbox_ui.rs`

- `DetailState`: `meta: Option<Arc<Meta>>`; add `seasons: Vec<SeasonIndex>`, `rows: Vec<SourceRow>`,
  `picked: Option<usize>` and `preview: Option<MetaPreview>`.
- `SeasonIndex { number, label, year, episodes: Vec<usize> }` holds indexes into `meta.videos`, built once when
  the metadata lands. Sort by episode number; do not trust the order received. Episodes with no season go in
  one group called "Episodes".
- `StreamFacts`: add `channels` and `origin`, and include both in the duplicate check.
- `SourceRow { picture, detail, size }`: display strings, built once. Leave `summary()` for the player.
- `stream_rank`: cinema recordings last, larger size breaks ties.
- Replace matching on error text (`err.contains("No stream addon")`) with
  `enum StreamProblem { NoAddon, Empty, Unreachable, BadAnswer }`.
- Clear `picked` in `lookup_episode`, `preview_episode` and `start_stream_lookup`. Set it in `play_stream`.
- `start_stream_lookup` must use the episode chosen by section 5, not always the first regular one.
- Add `cancel_queued_play`, and `play_from_start` which passes `start_position_ms: None`.
- Keep `stream_token`. It already discards late answers.

### `app/src/history.rs`: the one real data change

History keeps **one entry per title**, with one episode label and one position. Starting E8 erases E7's
progress, so ticks and progress bars cannot be drawn from it. Add:

```rust
#[serde(default)]
pub episodes: BTreeMap<String, EpisodeProgress>, // key: Video.id, e.g. "tt0903747:3:7"

pub struct EpisodeProgress { position_ms: i64, duration_ms: Option<i64>, finished: bool, watched_at: u64 }
```

- `#[serde(default)]` keeps old files readable. Convert an old `"S3 E7"` label once, on first open of that show.
- `record_start` sets the saved position to 0 before playback begins, so a source that fails to start loses
  your place. Leave the position alone until the player reports one.
- "Finished" is judged against the show's average length. A long finale could be ticked early. `PlayProgress`
  carries only a position; add the player's real `duration_ms` and prefer it.
- Clearing history clears this too.

Without this change everything else still works, with a tick or bar on only the last episode played.

### `app/src/lamplight.rs`

- `DetailZone`: `Play, Restart, Seasons, Episodes, SourcesButton, Sources`.
- `State`: replace the flat `detail_episode` with `detail_season`, `detail_episode` (position in season) and
  `season_memory: HashMap<u32, usize>`. Add `detail_sources_open`, `detail_source_top`, `stills`, `logos`.
- `ArtStore` and `trim_caches`: same pending, failed and uploaded sets for stills and logos.
- Split `draw_detail` into `draw_detail_hero`, `draw_play_line`, `draw_story`, `draw_season_tabs`,
  `draw_episode_rail`, `draw_source_list` and `draw_source_message`. The mockup script has the same pieces.
- Put positions in small functions (`episode_rect(slot)`, `source_rect(slot)`) shared with the pointer.
- Remove the three-card strip, the four-column source rows and the title and facts inside the sheet.

### `app/src/screen.rs`

- `step_detail_key`: replace with the tables in section 8. `selected_episode` goes through `SeasonIndex`.
- `handle_pointer`: add the Detail case.
- Back from Play still falls through to the existing search, home and catalogue handling.

### `BRAND-TRANSITIONS.md`

The flight target becomes 136, 940, 200 x 68, and the sheet top 524. Section 3.1 changes its crop.

### Order of work

1. Hero, logo, facts, sheet and film layout.
2. Source rows, pick versus focus, message states.
3. Season index, tabs, rail, stills, series source list.
4. Per-episode history: ticks, bars, resume, next episode.
5. Pointer and motion.

Each step can ship alone.

## 12. Edge cases

| Case | Result |
|---|---|
| 20 or more seasons | Windowed tabs. Tested in the mockup with 38 |
| 50 or more episodes | Same rail, faster when held |
| Only specials | One group, "Specials", as plain text |
| Series with no episodes listed | Synopsis on the left. Right: "No episodes listed yet". Button: "Check again", which reloads the metadata |
| Season numbers with gaps | Real numbers, only seasons that exist |
| Long title, no logo | Shrinks, wraps to three lines, then "…" |
| Long episode name | Cut on the tile, in full in the heading up to 1100 px |
| Long synopsis | Film five lines, episode two, episode in the source state five at 28 px |
| No backdrop | Canvas alone. The layout does not move |
| No poster, or a grey one | Tint falls back to Dusk Fire |
| No rating, year or length | Left out, with no stray separators |
| Metadata still loading | Hero, title and sheet drawn from `preview`; the rest fades in. Without a preview, "Loading title" |
| Metadata failed | "Couldn't load this title" and Try again |
| One source | One row, no position bar, "1 found" |

## 13. Critique against Lamplight

**Holds up**

- Fire is only ever focus. The artwork's tint is in the glass and canvas, never in a control.
- One sheet, not a grid of cards. No landscape. Nothing crosses the hero except its own title.
- Smallest text is 24 px. The lowest text contrast in the mockups is 4.7:1 (the facts line over The Simpsons,
  at 28 px); most is above 6.5:1. The 64 px placeholder numerals are 2.5:1 and purely decorative.
- Each selection also has a shape: tick, ring, play icon or words. Nothing depends on telling orange from cream.

**Weak points, accepted or to watch**

- **Dune is an orange backdrop**, so Fire stands out least there. The solid fill and the dark sheet carry it.
- **Choosing a source on a series takes a second screen.** This is the main trade. It buys five stills and
  two lines of overview, and Play already uses the best match.
- **You cannot choose a source without playing it.** Separate "select" and "play" actions would be slower for
  everyone to help a rare case.
- **Episode stills can spoil.** If that bothers people, a "hide unwatched stills" setting would be simple.
- **The sheet starts at y 524**, so low-set faces in the picture are hidden. It started at 540 before, so
  this is 16 px worse. Starting the crop 4% down keeps the most common face positions clear.
- **Logos vary.** Some are plain or thin. The Dune "PART TWO" line is small at this size, which is the logo's
  own design; the full name is not repeated elsewhere on the page.
- The mockups imitate the app's drawing functions but are not the app. Check contrast and the crop on the OLED.

## 14. Regenerating the mockups

```
python docs/mockups/make_detail_mockups.py            # all, then a contrast report
python docs/mockups/make_detail_mockups.py series     # names containing "series"
```

Needs Pillow, numpy and curl. It imports the drawing helpers from `make_controls_mockups.py`. Art is kept in
`<temp>/nuvio-detail-art`, or `$NUVIO_ART`. Offline, it draws the no-art states.

## 15. Implemented state (2026-12-26)

Implemented in `app/src/lamplight.rs` (`draw_detail`, `sheet_glass`, `source_list_area`,
`draw_title_logo_or_text`), `app/src/screen.rs` (`step_detail_key`, `pointer_detail`, focus map),
`app/src/torbox_ui.rs` (typed stream problems, source rows, season index, preferred episode, manual pick,
`play_from_start`), `app/src/history.rs` (per-episode progress, resume bug fix) and `app/src/s2.rs`
(duration in final progress).

Delivered: official title logo (alpha-trim, 420x150 fit, dark-logo recolor, CREAM/typed fallback, LRU 4),
full-bleed 560 px backdrop with corrected crop shared with Home, facts line, film sheet
synopsis/credits plus always-visible source list, series season tabs (Specials last, overflow
window) plus five-still episode rail with watched/progress/not-out marks, series source list as a
second sheet state, Play/Restart/Sources button and two-line Play words with resume/Your pick/Best
match/error states, typed lookup error states (loading, empty, unreachable, bad answer, no addon).
Remote tables from section 8 are implemented, including Back semantics, open-list handling and
held-episode acceleration after 8 repeats. Pointer hover/click covers Play, Restart, episode tiles,
the Sources button and source rows; pointer season-tab hits, rail slide/ring-fade/sheet cross-fade
micro-motion, and auto-advance to the next episode after playback finishes remain follow-ups.
Host-verified screenshots: local simulator captures for Ray Gunn film (sources focus, pick error),
Dexter series (default, source list, season 2 browsing, episode OK error state). TV verification
(crop, contrast, logo/still load time on the Mali GPU) still pending an explicit TV run.
