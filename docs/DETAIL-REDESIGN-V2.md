# Detail redesign v2: clean picture, one row of buttons, a real Library

Status: implemented 30 December 2026. Replaces the layout in `DETAIL-REDESIGN.md` (v1). Everything v1 says
about season order, episode choice, source wording, source ranking and per-episode history still applies.
Code references are to commit `4b133cd`; line numbers will drift, so function names are given too.

Implementation notes (30 December 2026): sections 3–9 are live in `app/src/lamplight.rs`,
`app/src/screen.rs`, `app/src/torbox_ui.rs`, `app/src/history.rs` and `app/src/library.rs`. Differences
from the mockups: TorBox downloads now live under Settings → TorBox downloads; films get the same
remote/pointer row and closed source list; the episode rail shows three tiles while the source list is
open; season tabs and episode tiles are pointer-hit using the same drawn rectangles.

Mockups are `docs/mockups/detail-v2-*.png`, drawn by `docs/mockups/make_detail_v2_mockups.py`.

## 1. The idea

**The picture fills the screen. Everything you can press is in one row at the bottom.**

- No sheet and no panels at rest. The picture fades to true black and the words sit on it.
- The row is always **Play, Library, Start over**, then the **source** at the far right.
- The source list is closed until you ask for it.
- **Fire** (orange) is where the remote is, once per screen. **Cream** ring or tick is what Play will use.

| You said | What was wrong | Now |
|---|---|---|
| "Noisy pattern for each banner" | Two faults, one still live. See section 3 | Smooth art, plain fade to black |
| "Add show/movie to library" | Shipped in `4b133cd` as a text pill after Start over | Bookmark button, always second, with clear saved and remove states |
| "Library is a list of TorBox streams, useless" | Replaced by saved titles in `4b133cd` | Same, tidied: section 9 |
| "Show/movie page needs a redesign" | A glass sheet hid half the picture; five sources always open on films | Sections 4 to 8 |

## 2. Mockup map

| File (`detail-v2-…`) | Shows | Fire is on |
|---|---|---|
| `movie` | Film, just opened | Play |
| `movie-add` | About to save | Add to Library |
| `movie-added` | Just saved | In Library |
| `movie-remove` | Saved and part watched | Remove from Library |
| `movie-resume` | Opened from Library, part watched | Resume |
| `movie-sources` | Source list open | Source 3 |
| `movie-failed` | The source did not start | Play |
| `movie-top-bar` | Focus moved up | Library in the top bar |
| `movie-long-title` | No logo, two-line name | Play |
| `movie-no-art` | No picture and no logo | Add to Library |
| `series-new` | Series never watched | Play S1 E1 |
| `series-episode` | Browsing season 3 | Episode 7 |
| `series-seasons` | Looking at season 4 while Play still means S3 E7 | Season 4 |
| `series-sources` | The episode's sources | Source 2 |
| `series-no-episodes` | No episodes listed | Check again |
| `loading`, `finding-sources`, `no-sources`, `error` | Waiting and failure | The button that helps |
| `library`, `library-empty` | Saved titles; nothing saved | Poster 4; Browse movies |
| `states` | Every button, source and episode state | n/a |
| `banner-before-after` | The noise, before and after, with a 6x enlargement | n/a |

Artwork, names and synopses are real. Sources, sizes, progress, times and Library contents are invented.

## 3. The noisy banner

**Cause 1, fixed in `4b133cd`:** a 480 x 100 noise mask was stretched over the bottom of every picture with
hard pixels. It appeared as a woven pattern.

**Cause 2, still in the code:** `build_sky` shrinks every backdrop to 960 x 540, and `upload_pending` uploads it
with `upload_nearest`. The TV then doubles each pixel into a hard 2 x 2 block, so edges are stepped and film
grain in the art becomes visible speckle. **Removing the mask alone will not fully fix the complaint.**

Posters have a milder form. They are 240 x 360, drawn at 216 x 324 with nearest filtering, which drops every
tenth row and column.

| Change | Where |
|---|---|
| Backdrop texture 1280 x 720 (`SKY_W`, `SKY_H`) | `lamplight.rs` constants |
| `upload_linear` for `sky`, `full` and `rest` | `State::upload_pending` |
| Remove the colour grade from `build_sky`. It lifts black by 2 to 8 levels, which makes OLED black glow purple | `build_sky` |
| Grade in the draw tint: Detail `[0.88, 0.88, 0.88]`, Home `[0.78, 0.74, 0.80]` to keep Home as it is | `draw_detail`, `draw_backdrop` |

Leave the splash logo on `upload_nearest`.

The renderer also adds a one-step dither to broad gradients (`crates/gfx`, `dither.glsl`). It prevents banding
and cannot be seen. **Keep it.** No other noise, grain or tint may be drawn over artwork.

### Fade

Colour is exact black `[0, 0, 0]`. Each pair of stops is one `Painter::rect` with whole-pixel edges.

| | Stops (y: alpha) | Corner `grad4` |
|---|---|---|
| Film | 330: 0, 470: 0.12, 610: 0.38, 750: 0.64, 890: 0.88, 1037: 1 | 0, 220, 1360 x 817 |
| Series | 250: 0, 360: 0.10, 450: 0.40, 525: 0.78, 590: 1 | 0, 200, 1360 x 390 |

`grad4` corners are top left, top right, bottom right, bottom left: alpha 0, 0, 0, 0.96.

### Crop and faces

The picture keeps its shape and starts 43 px above the screen, the same place as Home, so it does not jump
when a title opens.

| | Rect | uv |
|---|---|---|
| Film | 0, 0, 1920 x 1037 | `[0, 0.040, 1, 1.0]` |
| Series | 0, 0, 1920 x 590 | `[0, 0.040, 1, 0.5863]` |

Below the picture draw one black rect to y 1080. With no picture, draw black for the whole screen. Do not call
`paint_canvas` here: it puts a tint under everything.

Words stay in the left half, so a face there can sit behind them. The corner fade handles legibility. There is
no face detection.

## 4. Layout (1920 x 1080)

Content runs x 96 to 1824. Text y values are centre lines for `text_vcenter`. Bold is `FACE_BOLD`, medium is
`FACE_MED`. Nothing is under 24 px.

### Film: the words hang from the bottom

| Part | Position | Style |
|---|---|---|
| Buttons | y 952, 68 high, centre 986 | Section 5 |
| Credits | centre 900 | Label medium 26 SAND, names medium 26 CREAM, 32 between pairs |
| Synopsis | last line centre 846, 42 apart, up to 4 lines, 960 wide | Medium 30 CREAM |
| Facts | 58 above the first synopsis line | Star 28 `#FFDDA6`, rating bold 28 CREAM, rest medium 28 SAND |
| Logo | left 96, bottom edge 96 above the first synopsis line, at most 420 x 150 | v1 section 4 |
| Typed name | same bottom edge, 960 wide | Bold 68 down to 56, then up to three lines of 54, 62 apart |

With `n` synopsis lines, `first = 846 - 42 * (n - 1)`. A missing synopsis is treated as three lines, so the
name does not move when the text arrives.

Facts read `8.4  2024 · 2h 47m · Action, Adventure · Ends 11:54`. Leave out what is missing, with no stray dots.
"Ends" uses the time left when resuming. Credits show whole names only, never a cut one.

### Series: the words hang from the top

| Part | Position | Style |
|---|---|---|
| Logo | bottom 436 | As above |
| Facts | centre 474 | `9.5  2008–2013 · 5 seasons · Crime, Drama` |
| Season tabs | centre 546, 52 high, radius 26, 8 apart, at least 60 wide (label + 40) | "Season" medium 28 SAND, then numbers. Selected is bold CREAM on wash 0.20 |
| Note | right edge 1824, centre 546 | Medium 26 SAND: "Episode 7 of 13" or "13 episodes · 2011" |
| Episodes | 96 + 351n, y 600, 324 x 182, radius 18, five visible | Section 7 |
| Episode name | centre 826 | Bold 32 CREAM, then date and length medium 26 SAND |
| Episode text | centres 864, 898, full width | Medium 26 SAND, two lines |
| Buttons | y 952 | Section 5 |

When these lines describe the show instead: synopsis medium 28 CREAM at 826 and 864, cast at 900.

**Which words show.** The focused episode. If focus is elsewhere, the episode Play will use. The show's own
synopsis appears in two cases: while the season tabs are focused, and on a series you have never watched until
you first enter the episodes.

### Colours

| Name | Value |
|---|---|
| CREAM, SAND, INK, Fire | The existing constants, and `fire()` |
| Wash | `[1.0, 0.94, 0.86]` at the alphas below, flat, no rim, no shadow |
| List panel | `[0.078, 0.066, 0.070, 1.0]`, opaque |

The artwork tint is not used on this page.

## 5. The button row

Radius 34, 16 apart, starting at x 96. Width is `70 + label + 32`, plus `12 + detail` when there is one. The
icon is 34 px centred at x + 42. The label is bold 28 from x + 70, and the detail medium 26 SAND.

| State | Fill | Text |
|---|---|---|
| Focused | Solid Fire | All INK |
| Play at rest | Wash 0.24 | CREAM, detail SAND |
| Others at rest | Wash 0.14 | CREAM |
| Unavailable | Wash 0.05 | CREAM 0.36, skipped by focus |

No glow, no outline and no size change on focus.

### Play

| Situation | Icon and label | Detail |
|---|---|---|
| Film | Play | |
| Part watched film | Resume | 1h 12m left |
| Episode | Play / Resume | S1 E1 / S3 E7 · 24m left |
| Pressed before sources arrive | Starting soon | Back cancels |
| Nothing found | Search again (restart icon) | |
| Addon failed | Try again (restart icon) | |
| No addon | Open Settings | |
| No episodes, or title failed to load | Check again / Try again | |
| Not out yet | Play, unavailable | Airs January 4 |

If Play is unavailable when the page opens, focus starts on Library.

### Start over

Shown only when there is something to resume. An 84 px button with the restart icon that opens to "Start over"
when focused.

### Source

Right edge fixed at 1824. It grows to the left. Left padding 30, bold 28 name, medium 26 detail, medium 26
count, 28 px up-chevron centred at 1784.

| Situation | Shows | Can be focused |
|---|---|---|
| Best match | **4K Dolby Vision** Dolby Atmos, 10 sources | Yes |
| You chose one | **4K HDR10** Your pick, 10 sources | Yes |
| It did not start | Alert icon, **That source didn't start** Try another, 10 sources | Yes |
| Searching | **Finding sources** and three dots, no button | No |
| None | **No sources yet** New releases can take a few days | No |
| Unreachable | Alert icon, **Couldn't reach the stream addon** Check the TV's connection | No |
| Bad answer | Alert icon, **The stream addon gave a bad answer** Try again in a minute | No |
| No addon | **No stream addon set up** Add one in Settings | No |

Dots are still. They need no timer, so the screen can go idle.

**If the row gets crowded** (under 24 px between left and right groups), drop the source detail first, then the
time left in Play. Labels are never cut.

## 6. Library button

| State | Icon | Label |
|---|---|---|
| Not saved | `bookmark` | Add to Library |
| Just added, focus still here | `bookmark-fill` | In Library |
| Saved, focus elsewhere | `bookmark-fill` | In Library |
| Saved, focus arrives | `bookmark-fill` | Remove from Library |
| Title still loading and not already saved | `bookmark`, unavailable | Add to Library |

- OK acts at once. No confirmation, because pressing again puts it back.
- "In Library" confirms the save. "Remove from Library" appears only after focus leaves and returns, so a
  double press never shows a warning. Pressing OK while it says "In Library" removes it, like any toggle.
- After removal the label is "Add to Library" and focus stays.
- **Order.** Library comes straight after Play, before Start over. The shipped order puts Start over between
  them, so the Library button moves depending on whether you have watched the title.
- Saving a series saves the show, not an episode.
- Saving never touches progress, history, sources or TorBox. Removing does not either.
- **If the file cannot be written,** put the old state back and show the alert icon and "Couldn't update
  Library" in the source position until the next key press. `library::save` returns nothing today.

What is saved is already right in `SavedTitle`: id, kind, name, artwork addresses, year, rating, genres,
runtime, synopsis and time saved. Never a release name, file name or stream address.

The bookmark drawings exist in `assets/icons/` but are not in `nuvio_ui::icons::Icon`. Add `Bookmark` and
`BookmarkFill`. Replace the typed `▶ ✓ ↻ ★` characters on this page with the existing icons.

## 7. Episodes

Same five-tile window, held-key acceleration and season memory as v1.

| State | Look |
|---|---|
| Resting | Picture at 0.78 grey, 92 px black foot from alpha 0 to 0.92 |
| Remote on it | Full colour, 5 px Fire ring, 4 px gap |
| Play will use it | Full colour, the same ring in CREAM |
| Part watched | 6 px bar, 15 from the bottom, CREAM on CREAM 0.30 |
| Watched | Picture at 0.52, 34 px cream disc with a tick |
| No picture | Wash 0.10 and the number at 64 px, CREAM 0.34 |
| Not out | As "No picture", with "Airs January 4" at the top left |

The number (bold 26) and name (medium 24) sit 36 above the bottom edge. `STILL_W` and `STILL_H` become 324 and
182, so stills draw 1:1.

Changing season never changes Play. Landing on an episode does, after the existing 350 ms pause.

## 8. Source list

Opens above the source button. The picture, words and row do not move.

| Part | Value |
|---|---|
| Panel | x 1149, 675 wide, bottom 936, radius 28, opaque |
| Height | 16 + 76 for each row, up to six rows. Six rows start at y 464 |
| Row | 76 high, 8 px inside the panel, radius 22 when focused |
| Name | x + 72, y + 25, bold 28 |
| Sound and origin | x + 72, y + 54, medium 24 SAND |
| Size | right edge, bold 26 CREAM |
| Best match | under the size on row 1, medium 24 SAND |
| Mark | centre x + 36: tick for the one Play uses, play icon on the focused row |
| Position bar | 4 px at x 1810, only with more than six |

At 1149 it leaves the first three episodes and the left-hand words clear. While it is open on a series, hide
the right-hand note, wrap the episode text to 960 px, and shift the episode window so Play's episode is one of
the first three.

- **Looking changes nothing.** OK plays that source and makes it your pick.
- It opens on the source Play would use.
- The pick lasts until you leave the page or change episode.
- The list still loads by itself. Opening the page never waits for it.
- If the list is replaced while open, close it and focus Play.

## 9. Library page

`draw_library` in `4b133cd` already shows saved titles as posters. Keep it, with these changes:

| Now | Change |
|---|---|
| Count and hint under the title | "13 titles, newest first" on the title line, right edge 1824, centre 172 |
| Grid starts at y 256, rows 394 apart | Starts at y 232, rows 406 apart, so captions do not touch the next row |
| Second caption line at 21 px | "Movie · 2024", medium 24 SAND. The rating is on Detail |
| 4 px ring on the poster edge | 5 px ring with a 4 px gap, as on episodes |
| No progress | 6 px bar on part-watched **films** only. A bar for a whole series would be misleading |
| Empty page has nothing to press | "Nothing saved yet", how to add, and a **Browse movies** button |

OK opens Detail. Back from Detail returns to the same poster. If that title was removed, focus goes to the one
now in its place, or the last one. Removal happens on Detail only, so nothing can be deleted by accident here.

The TorBox page still says "Open library to browse your TorBox downloads." That is no longer true. Delete it.

## 10. Remote

| Focus | Left / Right | Up | Down | OK | Back |
|---|---|---|---|---|---|
| Play | stay / Library | Episodes, else top bar | stay | Play, or fix the problem | Cancel a queued start, else leave |
| Library | Play / Start over, else source | same | stay | Add or remove | same |
| Start over | Library / source | same | stay | Play from 0:00 | same |
| Source | previous button / stay | same | stay | Open the list | same |
| Source list | Left closes / stay | Previous, stops at first | Next, stops at last | Play this one | Close, focus source |
| Episodes | Previous / Next | Season tabs, else top bar | Play | Play it | Focus Play |
| Season tabs | Previous / Next, changes at once | Top bar | Episodes | Episodes | Focus Play |
| Top bar | Previous / Next | stay | Where you came from | Open that page | Where you came from |

- Focus starts on Play. Play then OK is the shortest path to watching.
- **Any button in the row leaves with one Back.** From episodes, tabs or the source list it
  takes two.
- Right from Library or Start over stays put when there is no source button.
- Leaving a row up or down needs a fresh press. Holding a key never jumps rows.
- Late data never moves focus. The two exceptions are a replaced source list and a playback failure; both go
  to Play.
- Back returns to where the title was opened from: Library, Search, Home, Movies or Series. The top bar marks
  that section.

**Pointer.** Moving over a button, tab, episode or source focuses it, and never starts a lookup. Click does what
OK does. The wheel scrolls the open list or the episodes. Clicking outside the list closes it. Use the same rect
functions for drawing and hit testing: `pointer_detail` currently repeats the widths by hand.

## 11. States

| State | What shows |
|---|---|
| Title loading | Picture, name and facts from the poster you came from. Play focused; OK queues a start. "Loading" at the right |
| Loading, nothing known | Black, "Loading title" at x 96 centre 900, no buttons |
| Title failed | Name if known, "Couldn't load this title" as the synopsis. Try again focused |
| Finding sources | The complete page. Only the source position waits |
| No sources, unreachable, no addon | Section 5. Library still works |
| Series without episodes | "No episodes listed yet" at 640, explanation at 684, no source |
| One season | "Season 1" as plain text, no tab focus |
| Many seasons | Windowed tabs from v1, ending before x 1420 |
| Late logo | v1 rule: wait 250 ms, then show the typed name |

## 12. Cost

No blur, no new shader, no new pass, no looping animation. Pixels filled, in millions, counted by the mockup
script. A 1080p screen is 2.07. These are counts, not frame times: **measure on the TV.**

| | v1 | v2 | v2, list open |
|---|---|---|---|
| Film | 7.31 | 4.98 | 5.38 |
| Series | 7.55 | 4.18 | 4.57 |

Texture memory for backdrops goes from 8.3 MB to 14.7 MB (four kept, `MAX_SKIES`). If that is too much, keep
three: 11.1 MB. Check the cost of linear filtering in the same measurement.

## 13. Implementation map

| Where | Work |
|---|---|
| `lamplight.rs`: `build_sky`, `upload_pending`, `SKY_*`, `STILL_*` | Section 3 and 1:1 stills |
| `draw_backdrop` (Home) | Tint only. Position unchanged |
| `draw_detail` | Split into `detail_hero`, `detail_name`, `detail_film_words`, `detail_tabs`, `detail_rail`, `detail_actions`, `detail_source_list` |
| `sheet_glass`, `source_list_area` | Delete once unused |
| `draw_title_logo_or_text`, `draw_facts_line` | Take a bottom edge or y as an argument; x 136 becomes 96 |
| New `detail_row(&DetailRowView) -> [Option<Rect>; 4]` | One place for button rects, used by drawing and `pointer_detail` |
| `State` | Add `library_just_added: bool`, cleared when focus leaves Library. Use `detail_sources_open` for films too |
| `DetailZone` | No new variants. `SourcesButton` now exists on films |
| `screen.rs`: `step_detail_key` | Section 10. Films no longer enter `Sources` directly |
| `screen.rs`: Back to Library | Set `pending_focus` from the saved index, clamped. Today only Movies and Series do this (`catalog_return`); `seat` gives Library 0, so your place is lost |
| `torbox_ui.rs`: `DetailState`, `open_detail` | Add `preview: Option<MetaPreview>`, filled by the caller. `auto_play` set while loading already survives `start_stream_lookup`, but `step_detail_key` returns early until `meta` exists, so OK must be handled before that |
| `torbox_ui.rs`: `toggle_library`; `library.rs`: `save`, `toggle` | Return `Result`, restore on failure |
| `draw_library` | Section 9 |
| `nuvio_ui::icons` | `Bookmark`, `BookmarkFill` |

Do it in this order. Each step can ship alone:

1. **Section 3.** Small, and it finishes the noise complaint.
2. Button row, Library states and Back.
3. Film layout and the closed source list.
4. Series layout.
5. Library page.

Tests worth having: row rects never overlap for the longest labels; the Library label sequence; focus for each
row of section 10; clamped return after removal; a failed save restores the state.

## 14. Critique

**Holds up**

- Lowest contrast on real art: 5.4:1. Over a pure white picture: 4.6:1 for body text, and 3.2:1 for the top line
  of a two-line 54 px name. The unavailable button is 3.1:1 on purpose.
- It avoids the stock streaming page: no shelves, no badges in boxes, no white Play button, no tinted panels.
  What identifies Nuvio is the lettering, cream on black, and the single lamp-orange focus.
- Selection never relies on colour alone. There is also a fill, ring, tick, icon or changed word.

**Trade-offs**

- **Choosing a source on a film takes one more press.** In return the picture is visible and the common case, Play,
  is not competing with a list of file sizes.
- **The page is black, not tinted.** Home, Movies and Library keep their warm canvas, so there is a small change
  of mood between them. It matches the player, which is where this page leads.
- **"In Library" becomes "Remove from Library" on focus.** The button grows and Start over shifts right. The
  words say exactly what OK will do, which is worth the movement.
- Four-line synopses reach higher into the picture. Longer ones are cut with "…".
- The top bar keeps its glass, so it is the one non-black surface here. Changing it affects every page.

**Not verified:** the mockups imitate the app's drawing functions. Check the fade, crop and orange on the OLED.

## 15. Open questions

1. **TorBox downloads** now have no page. Should they stay hidden, or live under Settings, TorBox?
2. Should Library offer All, Movies and Series once it passes about 30 titles? Left out until needed.
3. Should Library put part-watched titles first? It is newest saved first, so posters do not move around.

## 16. Regenerating the mockups

```
python docs/mockups/make_detail_v2_mockups.py            # all, then contrast and fill reports
python docs/mockups/make_detail_v2_mockups.py series     # names containing "series"
```

Needs Pillow, numpy and curl. It imports drawing helpers from the v1 scripts and keeps downloaded art in
`<temp>/nuvio-detail-art`, or `$NUVIO_ART`. It reports text under 24 px and text outside the safe area.
