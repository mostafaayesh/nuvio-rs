# Nuvio, reimagined: one lamp, one picture, one grid

Design proposal, 31 December 2026. Nothing here is built. Code references are to the working tree on that date.
Screens are 1920 x 1080. `NN` means the mockup in `mockups/` that starts with that number.

**The idea in three rules**

1. **One lamp.** Exactly one Fire orange thing is on screen, and it is where the remote is. When focus moves, the lamp
   moves. Nothing else does.
2. **One picture.** The title in focus owns the top of the screen, at the same size and place on every page. Pages
   change only how much darkness lies in front of it.
3. **One grid.** Seven columns. Everything is one, three, four or seven columns wide.

The look stays: near-black canvas, six Dusk inks, smoked glass, National Park, full-bleed artwork, the same six words
in the top bar. What changes is where things sit, what is shown, and why.

---

## 1. Diagnosis

From the code and a tour of every page in the simulator.

### Keep

- The open card. A focused poster that opens into a card is Nuvio's signature; no other TV app does it.
- Fire for focus only. `fire()` is a constant (`lamplight.rs:51`); artwork tints glass, never focus.
- Detail v2: words bottom left, one row of buttons, the source chip on the right.
- Playback controls v4 and the skip prompts. They are finished designs, and this one adds a single element.
- An idle screen draws no frames.

### Fix

| # | Problem | Evidence |
|---|---|---|
| 1 | **Home puts strangers first and you last.** Popular movies, popular series, then your history | `row_items`, `lamplight.rs:445` |
| 2 | **"Recently played" is not "carry on".** Finished titles stay in it. Next episodes never enter it | `recent_previews`, `history.rs:335` |
| 3 | Home shows one shelf. The next is a line of text ("Popular movies · Up"), and posters you pass vanish | `lamplight.rs:4436`, `4469` |
| 4 | **Movies and Series are 49 posters and no way to narrow them.** No filters, no second page | `draw_catalog`, `lamplight.rs:6393` |
| 5 | Grid captions are cut ("The Further Mis-…") at 24 px, with facts at 21 px | `lamplight.rs:6552`, `6583` |
| 6 | Only Home and Detail show artwork. Movies, Series, Library, Search and Settings feel like another app | simulator tour |
| 7 | A missing poster is a lone letter. While loading, a page reads "O S H O E" | `lamplight.rs:4457`, `6529` |
| 8 | Search splits the eye: results above, keyboard below, and a line telling you which key to press | simulator tour |
| 9 | Settings is one list with "Connect TorBox account" first and focused. Values are part of the label text | `settings_labels`, `torbox_ui.rs:815` |
| 10 | **Downloads prints raw file names** | `draw_torbox_downloads`, `lamplight.rs:7183` |
| 11 | The end of a film leads nowhere | no related titles anywhere |
| 12 | Unreleased titles sit in Popular, and Play then finds nothing | 4 of Cinemeta's first 49 movies have no release date |

### Bugs found on the way

Worth fixing even if nothing else here is built.

- **Grid posters are drawn twice**, in Movies and Series (`lamplight.rs:6518`) and in Library (`6876`). Both lines read `if focused || p.tex_rest(..) { p.tex(..) }`. `tex_rest`
  returns true when it *has* drawn, so the full-colour poster is painted over the dimmed one. It needs a `!`, as Home has
  at `4444`. This hides the resting look and costs 0.9 million pixels a frame.
- **A pointer can make the Home row run away.** Hovering a resting poster selects it (`pointer_home`,
  `lamplight.rs:1109`), the row slides, and a different poster is now under the still cursor.
- The pointer cannot highlight a poster in Movies, Series or Library, and the wheel works only on Home
  (`handle_pointer`, `screen.rs:501`).
- `record_start` (`history.rs`) gives a new episode the previous one's position until the first progress report, so a card
  can briefly show the wrong time left.

---

## 2. Spatial system

Mockup `24` draws these zones over four real pages.

### Grid

| Token | Value |
|---|---|
| Side margins | 96, content x 96..1824 |
| Column, gutter, pitch | 216, 36, 252 |
| Column starts | 96, 348, 600, 852, 1104, 1356, 1608 |
| Poster | 1 column, 216 x 324, radius 22 |
| Open card, keyboard, source pane | 3 columns, 720 |
| Search results | 4 columns, 972 |
| Row pitch in a grid | 360 |

### Vertical zones

| y | Home | Movies, Series, Library | Detail | Search |
|---|---|---|---|---|
| 40..108 | bar | bar | bar | bar |
| 178 | picture | title, 50 px | picture | title of the result |
| 230 | picture | facts, 28 px | picture | facts |
| 298 | picture | filters, 48 high | picture | number of results |
| 348..672 | picture | row 1 | picture | row 1 |
| 556 | shelf name | | words, from about 550 | |
| 588..912 | the shelf | | | |
| 708..1032 | | row 2 | words | row 2 |
| 952..1020 | next shelf's name at 958 | | actions | |
| 992..1080 | tops of the next posters | | "More like this", 1038 | |

**Safe area.** Text and focus rings stay inside x 88..1832 and y 40..1050. Only posters may cross an edge, and only to show
that there is more: 60 px of the neighbours at either side of a shelf, and the top 88 px of the next one.

### Type

National Park only. 24 px is the floor.

| px | Weight | Use |
|---:|---|---|
| 72 | bold | Sign-in code |
| 50 | bold | The title in focus, on grid pages |
| 38 | bold | Open card title, settings heading |
| 32 | bold | Shelf name |
| 30 | bold | Setting name |
| 28 | bold, medium | Buttons, facts, next shelf's name |
| 26 | bold, medium | Top bar, filters, card text |
| 24 | bold, medium | Smallest: badges, second lines in lists |

**Captions leave the posters.** Most posters already print their name. The title in focus gets one caption, at the top left, at
50 px. That also makes room for two whole rows.

### Surfaces, back to front

| Layer | Recipe | Used for |
|---|---|---|
| Canvas | `0.020 0.011 0.024`, warmer at the top on pages without a picture | everything |
| Picture | the existing crop, starting at v 0.040, tint 0.88 | the title in focus |
| Darkness | vertical ramps below, plus a shade at the lower left | legible text |
| Glass | existing `glass`, shadow moved from 10 to 4 px below | bar, open card, keyboard, settings |
| Solid pane | `0.078 0.066 0.070` | source list: rows must read over any picture |
| Lamp | Fire, `1.0 0.667 0.298` | focus |

Never put glass on glass. Inside a pane, use a flat wash of the rim colour at 7 to 20%.

**Ramps** (y, darkness)

- Home: 300 0, 400 .16, 490 .52, 570 .88, 640 1
- Grid pages: 60 0, 150 .18, 240 .55, 320 .90, 372 1
- Detail: as today. Its base changes from pure black to the canvas colour, so opening a title has no jump.

Checked against an all-white picture, the lowest text contrast is 4.6:1 (the 50 px title) and 5.0:1 (bar words).

### Focus

| State | Look |
|---|---|
| Focused picture (poster, card, episode, setting) | Fire ring, 5 px, 8 px outside the edge |
| Focused word (button, filter, key, row, bar) | Filled Fire, INK text |
| Chosen, while the remote is elsewhere | Same ring in CREAM, or a pale wash |
| Resting | Poster dimmed by `tex_rest`. Text in SAND |

The 3 px gap keeps the ring visible against orange posters such as Dune. A cream ring answers "where will I land when I go back
down?". The poster never grows: scaling softens it and moves its neighbours.

### Tint

- The title in focus tints the open card only, by the recipe `glass_impl` uses today.
- The bar, keyboard and settings are never tinted. They belong to Nuvio, not to a title.
- The tint changes in the same frame as the card, not with the slower backdrop.
- No artwork colour ever reaches the lamp, text, ticks or progress bars.

### Marks on a poster

One at most, in this order. All are CREAM.

1. Progress bar, 6 px, 24 px from the bottom: started and not finished
2. `New`, bottom left: an unwatched episode came out within 14 days and you were up to date
3. Tick, top right: finished

A title without a poster shows its **name** on a flat tile, never a letter.

---

## 3. Pages

Each page has one main thing. The rest is secondary, or hidden until asked for.

| Page | Main thing | Secondary | Hidden until asked |
|---|---|---|---|
| Home | Carry on with this | The rest of the shelf, the next shelf | Synopsis of something already started |
| Movies, Series | What is this poster? | Filters | Cast, plot, sources |
| Library | What you saved | Watching, Watched | |
| Search | The next letter | Results so far | |
| Detail | Play or Resume | Library, start over, source | Source list, more like this |
| Playing | The film | | Everything |
| End of an episode | Next episode | | |
| Settings | One setting | The other sections | TorBox details |

### Home: `01`, `02`, `03`, `04`

- **Shelf name** at y 556. **Open slot** at x 96..816, y 588..912. Four posters rest to its right.
- **The lamp stays in the slot and the shelf slides through it.** Right brings the next title in. The one you left remains as
  a 60 px sliver on the left, so Left visibly has somewhere to go.
- The top 88 px of the next shelf shows real posters. Down moves the whole shelf up into place.
- Each shelf remembers its position until the app closes.

The open card, top to bottom:

| Line | Started | Not started |
|---|---|---|
| Title, 38, two lines at most | Breaking Bad | Blade Runner 2049 |
| Facts, 26 | S3 E7 · One Minute | 2017 · 2h 44m · Action, Drama |
| Middle, 26 | "Watched on Sunday" | Synopsis, up to 3 lines |
| Foot, 28 | bar, then **Resume** 24m left | **Play** Ends 11:51 |

You need a reminder of *when*, not a synopsis, for something you already know. **OK opens Detail**, as today; it never starts
playback straight from Home. See question 1.

**The hero is the title in focus.** There is no separate banner and nothing rotates. A picture that changes by itself would
move the screen while you read, wear the OLED, and spend frames while idle.

### Movies and Series: `05`, `06`, `07`

- The picture shows through the top 372 px. Title and facts at the top left describe the focused poster and replace the page
  heading. The bar already says where you are.
- **Filters:** Popular, New, Highly rated, then genres.
  - Movies: Action, Comedy, Crime, Drama, Horror, Sci-Fi, Thriller
  - Series: Action, Comedy, Crime, Drama, Mystery, Sci-Fi
- Up from the first row goes to the filters, and Up again to the bar. A filter applies on **OK**, not on focus, so passing over one
  fetches nothing.
- The next 50 titles load when focus is two rows from the end, up to 200. The grid never says "49 titles".
- A series you have started adds "Next: S2 E4" to its facts.

### Library: `08`

- The same grid. Filters are **Saved**, **Watching** and **Watched**, each with a count. One that is empty is hidden.
- Saved is newest first. Watching is Keep watching without its limits (section 4). Watched is newest first.
- TorBox files are not here. They have no artwork or proper titles, so they stay in Settings.
- Empty (`23`): "Nothing saved yet. Choose Add to Library on any title and it stays here." Popular titles fill the grid below, so
  the page is still useful.

### Search: `09`, `10`

- **Keyboard on the left, answers on the right**, both visible at once.
- Six keys across, 100 x 92 each, A to Z then 0 to 9, then Space, Delete and Clear.
- Typing the first five letters of 36 well-known titles takes 24.4 presses on average against 26.1 today. The gain is small; the
  reason for the change is seeing results without leaving the keys.
- Right from the last key column enters the results. Left from the first result returns to the key you left.
- While the remote is on the keys, the first result has a cream ring, and its picture and name are shown.
- **Before typing:** "Search again" with your last three searches, then "Popular now". Without past searches, only "Popular now".
- No match (`23`): `Nothing called "blaqk"`, "Check the spelling, or delete a letter." Focus stays on the keyboard.

Cinemeta's search answers contain only a name, year, poster and background. Show name and year at once. Fetch the rest for the
focused result after 300 ms and fill it into the space already kept for it. `request_synopsis` already makes this request.

### Detail, film: `11`, `12`, `13`

The v2 layout stays. Three changes:

1. **"More like this"** with a chevron at y 1038. Down from the buttons opens the page in `15`.
2. **Sources are grouped by picture quality.** Today's list repeats "4K Dolby Vision" down every row. Quality becomes a row of
   filters with counts, and each row shows only what differs: sound, origin, size. Focus starts on the source in use.
3. **When there is nothing to play**, Play goes away. The buttons are "Add to Library" and "Check again", with the line "Nothing to
   play yet. New releases can take a few weeks." If the lookup failed instead, it says "Couldn't look for sources", with "Try again".

### Detail, series: `14`

- As v2: seasons, episode rail, words for the focused episode, buttons.
- Opens on the episode to watch next: the one you are part way through, else the first unwatched after the last one you finished,
  else S1 E1.
- The right of the season row says "6 of 13 watched" once you have started, and the number of episodes before that.
- Focus starts on Play. Up goes to the episodes, then the seasons, then the bar.

### More like this, and after a film: `15`

- One page with two uses. It opens by itself when a film ends, headed "You finished Dune: Part Two."
- It has two named rows: the director's other films, then the genre. Series get genre only, because Cinemeta lists no director
  for them.
- Back goes to the film's Detail page. Nothing plays by itself after a film.

### Playback: `18`, `19`, `20`, `21`

Controls v4, tracks, stats and prompts stay exactly as designed. One addition: **while paused, a small label above the line says
what this is** ("Breaking Bad  S3 E7 · One Minute", y 880..928). Someone walking in, or coming back after a phone call, should not
have to leave the film to find out.

- Skip prompt, next-episode card and its countdown: as in `SKIP-INTRO-DESIGN.md`, including the stop after three episodes in a row.
- Last episode available: no card. When it ends, you return to Detail with "You're up to date".

### Settings: `16`, `17`

Sections on the left, their settings on the right. Moving on the left changes the right at once.

| Section | Contents |
|---|---|
| Playback | Skip buttons, Play the next episode, Subtitles |
| Screen | Motion |
| Privacy | Clear watch history, Clear searches. Both ask first |
| Account | TorBox: connect, or plan, files and disconnect |
| About | Version, IntroDB credit |

- Focus starts on Playback, not on an account.
- A row holds a name, a sentence about what it does, and its value. Only on/off settings have a switch.
- Signing in happens inside the same pane. Show TorBox's own `friendly_verification_url` without `https://`.
- **Files** are listed by a readable name if the file name can be matched to Cinemeta, else as "Video file" with its size and
  progress. **Never the raw name.** The row exists only while signed in.

### Launch: `22`, `26`

The word and the leap stay as built. The mockup leaves out any landscape. On exit the lamp flies from the "i" to Home's open slot
and becomes its focus ring, over the existing 360 ms. If Home has no titles yet it lands on the first skeleton.

### Loading, empty and error: `23`

| State | Rule | Copy |
|---|---|---|
| Loading | Skeletons in the final layout. Words after 400 ms. No shimmer | "Loading movies" |
| One shelf failed | Leave it out. No message | |
| Offline, with stored data | Show it as normal. Say so only when a request fails | |
| Offline, nothing stored | One button | "No internet. Your library still opens. Playing needs a connection." **Try again** |
| Filter found nothing | Stay on the filter | "Nothing here right now" |
| No plot | Leave the lines out. Never "Plot unknown." | |

Copy rules: say what happened, then what to do. At most two short sentences. No service names, codes or file names outside
Settings > Account.

---

## 4. What to show, when and where

Mockup `25` shows every shelf for four households.

### Shelves on Home

At most **six** shelves, 12 titles each. A shelf has to earn its place.

| Shelf | Exists when | Contents and order | Source |
|---|---|---|---|
| **Keep watching** | 1 or more | See below | history, `last-videos` |
| **From your library** | 4 or more saved and never started | Newest saved first | `library.json` |
| **Popular movies**, **Popular series** | always | Cinemeta's order | `top` |
| **More from {director}** | You finished a film in the last 60 days, and 5 or more others qualify | Highest rated first | search, then `meta` |
| **More {genre}** | 3 or more finished in that genre in 90 days | Cinemeta's order | `top/genre=` |
| **New movies**, **New series** | 5 or more qualify | Newest first | `year/genre={year}` |
| **Family films for the holidays** | 1 December to 1 January | Cinemeta's order, rated 7.0 or more | `top/genre=Family` |
| **Highly rated** | 5 or more qualify | Cinemeta's order, movies 8.0+, series 8.5+, over 2 years old | `top`, 4 pages |

**Order**

1. Keep watching
2. From your library
3. Popular, for the kind you watch more (started titles, last 90 days; movies if equal)
4. First taste shelf: director if there is one, else genre
5. Popular, for the other kind
6. Then, until there are six: second taste shelf, New, holidays, Highly rated

**What may not appear in a discovery shelf** (every shelf except the first two)

- no poster, no release date, a release date in the future, or no rating
- anything you finished, or are already watching
- anything whose source lookup came back empty in the last 7 days
- New movies less than 45 days old or below 6.5: too often there is nothing to play yet. New stops at 270 days
- New series below 7.0

"Highly rated" must not use Cinemeta's `imdbRating` catalogue. Its first page today is mostly unrated and unreleased films.
`top`, filtered as above, gives The Shawshank Redemption, The Good, the Bad and the Ugly, and Gran Torino.

Sources are never looked up for a whole shelf. That would mean dozens of requests to the stream addon for titles nobody opened. The app
learns that something is unavailable only when you open it, and remembers.

**No repeats.** A title appears once on Home. Keep watching chooses first, then Library, then the taste shelves and holidays, then the
broad ones. Shelves with few candidates choose before those with many, whatever their place on the page.

### Keep watching

| Case | In the shelf? | Card says |
|---|---|---|
| Film, more than 2 minutes in and not finished | yes | Resume, time left |
| Episode, not finished | yes | Resume, S3 E7, time left |
| Episode finished, next one is out | yes | Play, S3 E8 |
| Up to date, and a new episode comes out | yes, marked `New` | "New episode, out yesterday" |
| Up to date, nothing new | no | |
| Finished film | no. It is in Library > Watched | |
| Untouched for 90 days | no, until a new episode. Still in Library > Watching | |

"Finished" keeps its current meaning: 95%, or within 10 seconds of the end.

**Order:** most recent first, where "recent" is the later of when you last watched and when the new episode came out. A new episode
therefore comes forward once, on its day, and then ages like everything else.

`last-videos` answers for many series in one request, with roughly the last 20 episodes of each. If yours is older than that, use the
full `meta`, which is already cached for 6 hours.

### When things may change

> Nothing moves while you are looking at it.

| Moment | What may change |
|---|---|
| Launch | Your shelves are drawn from disk in the first frame. Others appear as skeletons in their final places |
| Data arrives | A skeleton fills in. A shelf that turns out not to qualify is removed only if it is below the screen, else at the next visit |
| While on Home | Only artwork, progress and the clock |
| Back from Detail | Nothing moves. The bookmark and progress on that title are correct |
| Back from playing | Keep watching is sorted again. Focus follows the title you were watching |
| Away from Home for 30 minutes, or a new day | Home is dealt again when you return |

### Which picture

1. Backdrop: `background`. If missing, the plain canvas with the title's tint. Never a stretched poster.
2. Series on Home use the show's backdrop, not the episode still. A still can give away the plot.
3. A title on Detail uses the `logo` if there is one, else its name.
4. Stills of episodes you have not reached are shown today. See question 4.

### What comes from where

| Kind | Examples | Rule |
|---|---|---|
| Yours | Keep watching, Library | Always first. Works offline |
| Suggested | Popular, New, More from | Named for what it is. Never "For you" or "Recommended" |
| Provider | TorBox, the stream addon | Never named outside Settings. Never a shelf |

### Four households (`25`)

| | First run | A few evenings in | Mostly films | Mostly series |
|---|---|---|---|---|
| 1 | Popular movies | Keep watching (2) | Keep watching | Keep watching |
| 2 | Popular series | Popular movies | From your library | From your library |
| 3 | New movies | More from Denis Villeneuve | Popular movies | Popular series |
| 4 | Holidays | Popular series | More from Denis Villeneuve | More crime series |
| 5 | Highly rated movies | New movies | Popular series | Popular movies |
| 6 | | Holidays | More science fiction | New series |

A first run has no welcome page, no questions and no sign-in. It opens on something worth watching.

**Other states**

| State | Shows |
|---|---|
| Search, nothing typed | Last three searches, popular now |
| Search, no match | The sentence, keyboard keeps focus |
| Library empty | What to do, popular titles below |
| Detail with sources | Play, best source named on the chip |
| Detail, still looking | Play is usable. Pressing it starts the best source as soon as it arrives, as now |
| Detail, nothing to play | Add to Library, Check again |
| Episode ends, next is out | Next card, then it plays |
| Episode ends, none left | Detail, "You're up to date" |
| Film ends | "You finished …", director, genre |

### Fields

**Already there:** history with progress per episode, saved titles with `saved_at`, and Cinemeta's name, year, rating, genres,
runtime, director, cast, artwork and episodes.

**To add**

| Field | Where | For |
|---|---|---|
| `genres`, `director` | `HistoryEntry`, filled in `record_start` from `Meta` | taste shelves |
| `director` | `MetaPreview`. `top` sends it and we drop it | fewer requests for "More from" |
| `metasDetailed` answer | new type in `crates/data`. `CatalogResponse` reads only `metas` | new episodes |
| recent searches, 6 | new `searches.json` | Search again |
| nothing found: id and time | new `unavailable.json` | hiding dead ends |
| stored Home shelves | the `cache.rs` disk cache, through `get_stale` | a full first frame |

Taste lives only in these local files. Nothing about you is sent anywhere.

---

## 5. Navigation

Six destinations stay, in the same order. Downloads and TorBox become part of Settings > Account and stop being pages.

### Top bar

- The glass hugs its six words (x 530..1390, y 40..108). The clock has its own small pane at x 1708..1824. The empty glass between
  them goes, and the picture shows instead.
- It is present on every page except playback and launch.
- **Entry:** Up from the top row. The lamp lands on the current page's word.
- **Exit:** Down or Back returns to exactly where you were, marked in the meantime by the cream ring.
- **OK** goes to that page. On the current page it returns to the top of it.
- Moving along the bar never changes the page. Each change would cost requests and artwork.

### Back

One place replaces the four flags used now (`detail_entry`, `detail_from_search`, `detail_from_library`, `torbox_return`): a small stack
of `(page, focus)`, at most 8 deep. A page from the top bar clears it.

| Where | Back does |
|---|---|
| Something open (sources, confirmation) | Closes it |
| On the bar | Returns to the page |
| Search results | Returns to the keyboard, keeping the text |
| Keyboard | Returns Home, keeping the text for next time. Delete is a key, not Back |
| Filters | Returns to the grid |
| Detail, More like this | Where you came from, same focus |
| Movies, Series, Library, Settings | Home |
| Home, lower shelf | First shelf |
| Home, first shelf | Nothing today (`screen.rs:470`). See question 2 |
| Playing | As in controls v4: list, stats, controls, "Back again to stop", stop |

### Focus rules

1. Left and Right stop at the ends. No wrapping.
2. Down into a shorter row lands on the nearest column.
3. A held key repeats. It never crosses from content into the bar: that takes a new press.
4. Focus never lands on something that is not there yet. Skeletons can be focused; OK on one waits.
5. OK acts on key down, once. Repeats are ignored.

### Keys

| Key | Browsing | Playing |
|---|---|---|
| Arrows, OK, Back | as above | as controls v4 |
| Play | Home and Detail: play or resume the focused title | Play or pause |
| Red | nothing | nothing |
| Info | nothing | Stats |

Play on Home is the shortcut for people who want it, without making OK unpredictable. Coloured keys stay unused: nothing on screen
would explain them.

### Pointer

- Pointing at something focuses it, on every page.
- **On Home, pointing at a resting poster gives it a ring but does not open or move it.** A click brings it into the slot, and a second
  click opens Detail. This stops the runaway row.
- The wheel moves one shelf on Home, one row in grids, one row in lists.
- The first arrow press hides the cursor and continues from what it last pointed at.
- Every target is at least 48 px high, and keys are 100 x 92.

---

## 6. Motion

Mockup `26` shows nine moves as real frames. **The lamp travels, the room stays.** If two things would move, one of them is wrong.

### Tokens

All times exist in `motion.rs` today, except `STAY` and `FILL`.

| Token | Value | Curve | Use |
|---|---|---|---|
| `LEAVE` | 90 ms | linear | Old words go |
| `STEP` | 160 ms | out-cubic | Lamp between neighbours, bar pill |
| `PAGE` | 200 ms | out-cubic | Words of a deeper page |
| `BACK_PAGE` | 140 ms | out-cubic | Words when going back |
| `FLIGHT` | 240 ms | out-cubic | Lamp from page to page |
| `DIM`, `DEVELOP` | 170, 300 ms | existing `ease` | Backdrop out, in |
| `LAUNCH` | 360 ms | in-out-cubic | Splash lamp to the first card |
| `SOURCE_LIST` | 120 ms | out-cubic | A pane opens |
| `RISE` | 28 px | | Distance words rise when going deeper |
| `STRIP`, `GRID`, `PILL` | springs | | Shelf, grid row, pill |
| `STAY` (new) | 300 ms | | Rest before a backdrop or details are fetched. Names an existing number |
| `FILL` (new) | 160 ms | out-cubic | Artwork into a skeleton |

### What moves

| Event | Lamp | Everything else |
|---|---|---|
| Along a shelf | still | The shelf slides one column, 252 px, `STRIP`. The card's words change at once |
| Between shelves | still | Shelves move up 404 px, `GRID`. The picture follows after `STAY` |
| In a grid | glides, `STEP` | Nothing. The poster leaving and the poster arriving change brightness at once |
| Grid scrolls | still | Rows move 360 px, `GRID` |
| Along the bar | the pill glides, `PILL` | Nothing |
| Bar to a page | pill flies to its target, `FLIGHT` | New page fades in, `PAGE`, no slide |
| Open a title | card or poster to Play, ring becoming a fill, `FLIGHT` | Picture stays. Words rise 28 px, `PAGE` |
| Open from a grid | the same | The ramp opens over `PAGE`: the picture is already in place |
| Back from a title | flies back, `BACK_PAGE` | Words fade. No slide |
| Sources open | jumps to the current source | Pane rises 16 px and fades, 120 ms. Closes in one frame |
| Setting or filter applied | still | Switch or list changes at once |
| Typing | jumps, no glide | Letter appears in the same frame. Results change in place |
| Player controls | instant | Fade in 120 ms, out 160 ms |
| Skip and next prompts | instant | Fade 120 ms. Nothing slides over a film |
| Saving | still | The bookmark pops, 220 ms, as now |

### Rules

- **A key press is never delayed by an animation.** A new press starts from wherever the lamp is and re-aims it.
- When a key is held, the lamp jumps from the third repeat on.
- Text, icons and artwork move by whole pixels. Lamp, ring and fades may use fractions.
- A lamp in flight never decides anything. Input goes by the real focus.
- Nothing moves at rest, except the loading dots, one step every 300 ms.

### Reduced motion

No travel at all: the lamp appears at its target, pages and panes fade in 80 to 100 ms, shelves jump, the backdrop cuts in one 80 ms fade.
The splash holds one still frame, as today.

---

## 7. Mockups

`mockups/make_reimagine_mockups.py` draws all of them and then checks them. It needs Pillow and numpy and never uses the network.

```
python docs/reimagine/mockups/make_reimagine_mockups.py            # everything, then the checks
python docs/reimagine/mockups/make_reimagine_mockups.py home       # names containing "home"
python docs/reimagine/mockups/make_reimagine_mockups.py --drawn    # drawn stand-ins instead of real artwork
```

| | | | |
|---|---|---|---|
| `01-home` | `02-home-first-run` | `03-home-new-episode` | `04-home-top-bar` |
| `05-movies` | `06-movies-filters` | `07-series` | `08-library` |
| `09-search-start` | `10-search` | `11-detail-film` | `12-detail-film-sources` |
| `13-detail-film-unavailable` | `14-detail-series` | `15-after-film` | `16-settings` |
| `17-settings-sign-in` | `18-player-paused` | `19-player-tracks` | `20-player-skip-intro` |
| `21-player-next-episode` | `22-splash` | `23-states` | `24-system` |
| `25-home-recipes` | `26-motion` | | |

- **Artwork.** Real pictures come from the cache the older generators leave in the temp folder. On a machine without it, stand-ins are
  drawn, so the files will differ from these. With the same cache, two runs gave identical files.
- **The checks** cover text size, margins and overlap on all 22 screens, contrast on real and white pictures, pixels filled, and
  key presses in Search. All pass.
- **Illustrative:** sources, sizes, progress, dates and the sign-in code. In `25`, most shelves come from live Cinemeta answers of
  31 December 2026; the first seven popular movies were chosen by hand.

---

## 8. Building it

Each phase can ship alone. The order puts the largest benefit at the lowest risk first.

| Phase | What | Where | Risk |
|---|---|---|---|
| **0. Repairs** | The double draw, the runaway row, wrong time left on a new episode, raw file names, a name instead of a letter | `lamplight.rs:6518`, `6876`, `4457`, `6529`, `pointer_home`, `draw_torbox_downloads`; `history.rs` `record_start` | low |
| **1. Your shelves first** | Keep watching with its rules, up to six shelves, no repeats, frozen order | new `app/src/shelves.rs`; `HomeState` becomes a list of shelves; `row_items`, `home_rows`, `load_home` | medium: focus and history |
| **2. Home layout** | Two shelves, slivers, new ring, bar that hugs its words | new `home.rs` from `draw_page`; `top_bar`, `nav_pill_layout`, `pointer_home` | medium |
| **3. Browse** | One grid for Movies, Series, Library and After a film; filters; paging; picture and caption on top | new `browse.rs` from `draw_catalog` and `draw_library`; `CatalogState`, `open_catalog` | medium |
| **4. Search** | Keyboard left, results right, past searches | new `search_ui.rs` from `draw_search`; `SEARCH_TILES`, `search_tile_pos`; the Search part of `step` | medium |
| **5. Back and Detail** | Focus stack, grouped sources, nothing to play, More like this | `screen.rs` `step`, `step_detail_key`; `draw_detail_source_list`; `play_source_index` | **high**: every page depends on Back |
| **6. Settings** | Sections, account in place, no TorBox pages | `settings_labels`, `settings_toggle`, `draw_settings`, `draw_torbox`, `on_action`; `prefs.rs` | low |
| **7. The lamp** | Flights between pages, launch to first card, paused label | `motion.rs`, `screen.rs` `entrance_painter`, `controls.rs` `view`, `lamplight.rs` `player_line` | medium: TV frame time |

Notes

- **`shelves.rs` should be plain functions** from history, library, catalogues and a date to a list of shelves. Then every rule in
  section 4 is a unit test, and the four households are four fixtures.
- Settings actions are matched by label text today (`torbox_ui.rs:974`). Give each an enum before changing any wording.
- `Page::Downloads` and `Page::TorBox` stay until phase 6. Do not remove them earlier.
- Flights come last on purpose. They are the most visible part and the only one that depends on numbers we do not have from the TV.

### Quality ratchets

`draw_page`, `draw_catalog`, `draw_library`, `draw_search`, `draw_settings` and `draw_torbox` all carry complexity exemptions, together
1,223 lines. This work replaces them, so:

- new files contain no `#[expect]` or `#[allow]` for complexity; `legacy_complexity_attrs` falls from 31 to 25 or lower
- `draw_detail` (844 lines) is split only where phase 5 touches it, and may not grow
- `owned_unsafe` stays at 21, `lock_packages` at 201. No new dependency
- the IPK stays within its 64 KiB allowance. There are no new assets: icons, fonts and splash are the present ones

### Performance budgets

| Measure | Now | Budget |
|---|---:|---:|
| Pixels filled, Home | 5.07 M | 5.4 M |
| Pixels filled, grid pages | 4.21 M | 5.2 M |
| Pixels filled, Search | not measured | 6.9 M |
| Pixels filled, Detail | about 7.1 M | 7.5 M |
| Frames while idle | 0 | 0 |
| Frame time while moving, on the TV | not measured | 95% under 16.6 ms |
| Key press to lamp moving | not measured | next frame |
| Your shelves on screen after launch | after the network | first Home frame |
| Posters in memory | 28 | 28. Home uses up to 15, or 23 while changing shelf; a scrolling grid 21 |
| Backdrops in memory | 4 | 4 |
| Texture uploads while moving | 2 a frame | 2 a frame |
| Requests to build Home | 2 | at most 10 at launch, then cached |
| Requests to the stream addon while browsing | 0 | 0 |

Fill figures are estimates from the generator, which counts every shape the Painter would draw. They compare designs; they are not
TV measurements.

- No blur, new shader, full-screen pass or scaling poster.
- **Measure phase 0 on the TV before phase 2.** `MOTION-PROPOSAL.md` already says that a screen near 16.6 ms gets no more motion.
- If a grid page misses its budget, first use a plain canvas instead of its picture while scrolling.
- "More from" costs one search and up to 20 `meta` requests, because search answers carry no director. Do it in the background after Home
  is idle, once per finished film, and keep the answer for a week. It is not part of the 10.

### Check on the TV

1. Is a 5 px ring, 8 px out, clear from three metres on a bright poster?
2. Do the slivers look deliberate, or cut off?
3. Does the picture behind Movies help, or compete with the posters?
4. Hold Right on Home for five seconds, then press OK at once. Is the title that opens the one you meant?
5. Magic Remote: rest the cursor on the third poster. Nothing should move.

---

## 9. Questions for you

1. **Should OK on Keep watching start playing at once?** Proposed: no. OK always opens the title, and the Play key resumes. It is one more
   press, but the source is visible first and OK means one thing everywhere.
2. **What should Back do at the top of Home?** It does nothing now. Proposed: focus the top bar, and on a second press ask "Leave Nuvio?".
3. **How long should a forgotten title stay in Keep watching?** Proposed: 90 days, with no "remove" command. If you want to remove titles by
   hand, that needs a button on Detail.
4. **Should pictures and plots of episodes you have not reached be hidden?** Proposed: show them, as now. A setting could hide them.
5. **Is TorBox right to live only in Settings?** That is where this puts its files. If you play them often, they could be a fourth filter in
   Library instead.
6. **Are the holidays the only season worth a shelf?** Proposed: yes, for now. Each other one needs someone to choose dates and a genre.

## 10. Resolved decisions (user, 2026-12-30)

1. **OK on Keep watching is configurable.** Default: OK opens the title and the Play key resumes; a setting switches OK to start playing immediately.
2. **Back at the top of Home:** focus the top bar; a second Back asks "Leave Nuvio?".
3. **Keep watching expiry:** 90 days, with no manual remove command.
4. **Unwatched episodes:** show stills and plots as now.
5. **TorBox files:** Settings only, not a Library filter.
6. **Seasonal shelf:** holidays only, for now.

## 11. Implementation tracker

- 2026-12-30 Phase 0 repairs landed: grid double-draw fixed (`tex_rest` negation in Movies/Series and Library), Home pointer hover anchored 24 px so a sliding row cannot chase the cursor, `record_start` resets a new episode to position 0, TorBox downloads show type/size/state (no raw filenames), missing posters show the Show glyph instead of a lone letter.
- 2026-12-30 Phase 1 shelves: new pp/src/shelves.rs builds Home shelves (Keep watching, From your library, dominant Popular, genre taste, other Popular, New movies, New series, holidays, Highly rated) with no repeats, max 6 x 12; TorBoxModel.home_shelves rebuilt on bump; Home row focus widened to six rows; history carries genres/director.
- 2026-12-30 Phase 2 slice: top bar glass now hugs the six nav words with a separate clock pane at x1708..1824 y40..108; cache region widened to the top strip; Home resting poster placeholders use the Show glyph.
- 2026-12-30 Phase 3: Movies/Series show the focused title and facts at top left, a filter row (Popular, New, Highly rated, genres) at y286 applied on OK, grid starts at y348 with 360 pitch; paging loads more from Cinemeta when focus is within two rows of the end (up to 200); Highly rated gathers 4 top pages filtered by rating/age.
- 2026-12-30 Phase 6: Settings now has a left section column (Playback, Screen, Privacy, Account, About) and a right pane; focus starts on Playback, Left enters sections, Right/OK enters rows, Account shows status card and actions, About lists version/credits; pointer clicks map to sections/rows; old flat SETTINGS_ROW constants removed.
- 2026-12-30 Phase 4: Search uses a 6-column keyboard (100x92 keys) on the left and the selected result card with remaining results listed on the right; keyboard grid geometry updated in torbox_ui (positions/indexes + tests) and screen.rs tile rects.
- 2026-12-30 Phase 5a: unified Back stack (BackEntry page+focus, max 8) replaces detail_entry/detail_from_search/detail_from_library/library_return/search_return_index/catalog_return; restore returns to Home/Movies/Series (loaded catalog, focus restored)/Library/Search (result focus)/Settings. Home Back at the top shelf focuses the top bar; Back on the bar asks Leave Nuvio? (OK exits, any other key cancels).
- 2026-12-30 Phase 5b: Detail nothing-to-play wording follows the spec (Check again / Nothing to play yet / New releases can take a few weeks; failed lookups show Couldn't look for sources). Source pane gains a quality summary strip with counts across the top.
- 2026-12-31 Keyboard alignment fix: Search now matches mockup 10 — left glass pane x96 y138 w720 h872 holds the query field (124,158 664x86) and a 6x6 key grid (x0 124, y0 284, keys 100x84, gap 13, pitch 100); the bottom row is three double-width keys Space/Delete/Clear; right side shows the focused result title/facts/count and a 4x2 poster grid (rx 840, 216x332 pitch 252x360, selected ring cream on keys / Fire in results).
