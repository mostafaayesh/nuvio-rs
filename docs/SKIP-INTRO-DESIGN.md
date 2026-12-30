# Skip intro and next episode

Adds two prompts to playback v4 (`docs/PLAYBACK-CONTROLS-V4.md`): a **Skip intro** pill and a **Next episode** card.
Mockups: `docs/mockups/skip-*.png`, made by `docs/mockups/make_skip_mockups.py`.

Status: **implemented in the app, 30 December 2026** (host clippy/tests green; TV verification pending).
- `app/src/skip.rs` is the prompt state machine from the appendix; `crates/data/src/skip.rs` fetches and maps IntroDB.
- `app/src/controls.rs` + `app/src/lamplight.rs` draw and drive the prompt (`FOCUS_PROMPT`, quiet skip seek, Back/OK rules).
- `app/src/s2.rs` starts the IntroDB lookup asynchronously on play (only when enabled), prefetches the next episode's source 30 s before the card, and reports `PlayEnd` / completion.
- `app/src/torbox_ui.rs` resolves the next aired episode from Cinemeta, handles the race-safe next-episode lookup, and remembers three consecutive automatic starts.
- Decisions (user, 30 Dec 2026): IntroDB lookups **on by default**, with a Settings switch and the ODbL credit in Settings; **Play next episode on by default**, with a Settings toggle (`Skip prompts: On/Off`, `Play next episode: On/Off`).

## 1. The idea

- **One prompt, one corner, one key.** Bottom right, above the v4 line. OK does what it says.
- **It leaves by itself.** 8 seconds, then the picture is clean again. Missing it costs nothing: it is still there when
  the controls are opened.
- **Nothing is skipped without a key press.** The only thing that ever happens by itself is the next episode starting at
  the true end of the file, after a visible 10 second countdown, and that can be switched off.
- **Nothing known, nothing drawn.** No spinner, no greyed-out button, no "no intro found".

Orange keeps its meaning. While the controls are hidden, the prompt is the only thing OK can act on, so it is focused and
lit. When the controls are open, the line has the focus and the prompt turns to smoke.

## 2. Mockup map

| File `skip-` | Shows |
|---|---|
| `intro-focused` | The pill over the picture: OK skips |
| `intro-available` | Controls open, focus on the line, pill unlit |
| `intro-controls-focused` | Controls open, Up pressed, pill lit, the line's handle at rest |
| `intro-white` | The unlit pill over the brightest picture |
| `intro-skipping`, `intro-skipped` | After OK: the v4 chip, waiting, then landed |
| `intro-unavailable` | No intro known: plain v4 controls |
| `outro-next` | The card during the credits |
| `outro-next-countdown` | The last 10 seconds |
| `outro-next-long` | Two-line title, controls open, bright picture |
| `outro-next-finding`, `outro-next-unavailable` | Looking for a source, and none found |
| `outro-dismissed` | Back was pressed on the card |
| `outro-credits-scene` | Credits with a scene after them |
| `states` | Every state on one sheet |
| `zones` | Where the prompts sit, against every other part of the player |

## 3. When a prompt appears

| Rule | Value | Why |
|---|---|---|
| Wait inside the segment | 1 s of undisturbed playback | Skipping past an intro must not flash it |
| Stay | 8 s, or until the segment ends | Long enough to find the remote |
| Not offered with less than | 5 s left | Not worth a press |
| OK guard | First 500 ms after it lights | A press already on its way was meant to pause |
| Offered again | Only after leaving the segment and coming back | Undoing a skip brings the offer back |

It does not appear while loading, during a skip, or while paused. An arrow, Rewind or Fast forward uses the offer up.

### Which prompt

| Position is in | Next episode exists | Prompt |
|---|---|---|
| Intro | either | Skip intro |
| Recap | either | Skip recap |
| Credits, running to within 10 s of the end | yes | Next episode |
| Credits, running to within 10 s of the end | no | none |
| Credits, with 10 s or more after them | either | Skip credits. The scene after them is never skipped for the next episode |
| Last 20 s, credits unknown | yes | Next episode |
| Last 20 s, credits unknown | no | none |

Movies use the same table and never have a next episode, so they only show the pills.

"Next episode" is the next one in season order that has already aired, crossing seasons. Specials are never next.

## 4. Layout (1920 x 1080)

Both prompts hang from the same corner: **right edge x 1824, bottom edge y 872**. That leaves 66 px to the top of the
handle (y 938).

### Pill

| Part | Value |
|---|---|
| Height, radius | 56, 28 (y 816..872, centre 844) |
| Width | 28 + label + 14 + icon 28 + 24 |
| Label | bold 28, starts 28 in |
| Icon | `FastForward` 28, centre x 1786 |
| Skip intro | x 1600..1824 |
| Skip recap | x 1590..1824 |
| Skip credits | x 1572..1824 |

### Card

| Part | Value |
|---|---|
| Box | x 1364..1824, radius 28 |
| Height | 104 with a one-line title (y 768..872), 138 with two (y 734..872) |
| First line | medium 24 SAND, x 1392, centre at top + 34: `Next episode  ·  S3 E8` |
| Title | bold 28 CREAM, x 1392, centres at top + 70 and top + 104, at most 324 px wide |
| Disc | 64 across, centre x 1772, vertically centred. `Next` icon 30 |

- Titles wrap to two lines and then end in an ellipsis. No title: show "Episode 8".
- **No still.** It would double the card and needs a texture upload during playback, all to decorate a yes or no. The
  contract does not ask for one.

### Safe zones

`make_skip_mockups.py --check` tests these boxes and fails if a prompt meets anything but the track list.

| Part | Box | Meets a prompt? |
|---|---|---|
| Line and handle | y 938..982 | no, 66 px apart |
| Row: left pill, chip, options | y 980..1036 | no |
| Stats, short or full | x 96..712, y 48..360 | no |
| Track list | x 1364..1824, y 676..972 | **yes, so the prompt hides while a list is open** |
| Subtitles, two lines (assumed) | x 372..1548, y 880..1010 | no, 8 px below a card, 52 px left of a pill |

Faces are rarely in the bottom right corner, but that cannot be guaranteed. The pill covers about 0.6% of the frame for
8 seconds, which is the real protection.

## 5. Look

Everything reuses v4. No new colour, surface or shader.

| Part | Lit (OK acts on it) | Unlit |
|---|---|---|
| Pill fill | FIRE `(1.0, 0.667, 0.298)` | `player_smoke` |
| Pill label and icon | INK `(0.129, 0.071, 0.055)` | CREAM `(1.0, 0.953, 0.886)` |
| Card fill | `player_smoke` | `player_smoke` |
| Card disc | FIRE | CREAM at 0.14 |
| Card disc icon | INK | CREAM |

On the card only the disc lights. A 460 px orange slab would pull the eye off the picture.

## 6. States

| State | Drawn | Ends |
|---|---|---|
| Nothing known, or already past it | Nothing | |
| Offered, controls hidden | Lit prompt | OK, Back, an arrow, 8 s, or the segment ends |
| Offer over, still inside the segment | Nothing | Open the controls to reach it |
| Controls open | Unlit prompt. Up from the line lights it | With the controls |
| Track list open, or paused at rest | Nothing | |
| Intro skipped, waiting | v4 chip: `1:55  +1:03` and dots. The pill goes at once | Landed |
| Intro skipped, landed | Same chip with the arrow | 800 ms, as in v4 |
| Skip refused | v4 note "Couldn't jump" | 3 s |
| Next episode, looking | "Finding a source", dots in an unlit disc | Found or not |
| Next episode, no source | "No source found", alert icon, no disc | 8 s. Shown once, never counts down |
| Last 10 s | "Next in 8 s", counting down | The episode ends |
| Card dismissed | Note "Will stop at the end" | 3 s |

The chip is the skip feedback. It says how far and where you landed, which "Intro skipped" would not.

## 7. Remote and pointer

### Controls hidden, prompt showing

| Key | Does |
|---|---|
| OK | Takes the offer. In the first 500 ms, and on a card that is not ready: pauses, as always |
| Back | Dismisses the prompt, nothing else |
| Left, Right, Rewind, Fast forward | Skip as in v4. The prompt goes |
| Up, Down | Open the controls on the line. The prompt stays, unlit |
| Play, Pause, PlayPause | As in v4. These always pause, even while the prompt is lit |
| Info, Audio, Subtitles, Stop | As in v4 |

### Controls open

| Focus | Key | Does |
|---|---|---|
| Line | Up | To the prompt, if there is one and it is ready. Otherwise nothing, as in v4 |
| Prompt | OK | Takes the offer, closes the controls |
| Prompt | Down | Back to the line |
| Prompt | Left, Right, Up | Nothing |

If the segment ends while the prompt has the focus, the focus moves to the line. OK must never land on something else.

### Back, with the prompt added

1. Closes a track list, or cancels an unsent jump
2. **Dismisses the prompt, if the controls are hidden**
3. Closes stats
4. Hides the controls
5. "Back again to stop"
6. Stops

The 600 ms guard also starts when a prompt leaves by itself, so a Back aimed at it cannot count toward stopping.

### Pointer

Playback reads no pointer events yet (v4, section 7). When it does: pointing at the prompt lights it, a click takes the
offer, and the target is the drawn box plus 12 px on every side. Pointer movement opens the controls, so the prompt is
unlit until it is pointed at.

## 8. The end of an episode

| At the true end of the file | Result |
|---|---|
| Next episode, source ready, countdown seen | It starts |
| Next episode, source still being looked up | Detail opens on it and starts it when the source arrives |
| Next episode, no source | Detail opens on it, showing why |
| Card was dismissed with Back | Detail, as today |
| "Play next episode" is off | Detail, as today. The card still appears, without a countdown |
| No next episode, or a movie | Detail, as today |

- The countdown is the file running out, not a timer. Pausing stops it, and no credits are cut.
- It never starts an episode it has not announced. Jumping straight to the last second goes to Detail.
- **Three in a row.** After three episodes have started by themselves without a key press, the next one waits. This is
  instead of a "Still watching?" dialog.
- OK on the card counts as watching the episode to the end (see the trap in section 11).

## 9. Motion

| Event | Full | Reduced |
|---|---|---|
| Prompt appears | Fade 120 ms | Fade 100 ms |
| Prompt leaves by itself, or on Back | Fade 160 ms | Fade 100 ms |
| OK | Gone at once, the chip appears at once | Same |
| Lit to unlit, Finding to ready, each second | Instant | Same |
| Waiting dots | One step every 300 ms | Same |

There is no rise. v4 allows no slide or scale over video, and movement at the edge of the eye is exactly what an
unobtrusive prompt should avoid. There is no shrinking ring for the 8 seconds either: it would redraw every frame and put
pressure on a choice that does not matter.

## 10. HDR and cost

The prompts are drawn inside the existing 0.75 `output_gain`, with the v4 smoke alpha for HDR. Contrast is the lowest on
the screen over a full-white frame. Fill is counted from the shapes, **not measured on the TV**.

| Screen | Contrast SDR | HDR | Touches | Fill |
|---|---|---|---|---|
| Pill, lit | 9.6:1 | 5.7:1 | 0.6% | 0.02 MP |
| Card | 5.2:1 | 4.7:1 | 2.3% | 0.08 MP |
| Controls and pill | 5.2:1 | 4.7:1 | 2.8% | 0.12 MP |
| Controls and two-line card | 5.2:1 | 4.7:1 | 5.2% | 0.25 MP |

A settled prompt draws no frames, except one a second during the countdown and one every 300 ms while looking for a
source. **OLED:** nothing here stays longer than 25 seconds with the controls hidden.

## 11. Building it

### What the app needs

```rust
pub struct Segment {
    pub kind: SegmentKind,   // Intro, Recap, Credits
    pub start_ms: i64,
    pub end_ms: Option<i64>, // None: runs to the end of the file
}

pub struct NextEpisode {
    pub video_id: String,    // Video::id
    pub label: String,       // episode_short_label: "S3 E8"
    pub title: String,       // Video::display_title, or "Episode 8"
}
```

The next episode needs no provider. It comes from `detail.meta.videos`, using `build_seasons` and `video_is_out`, the way
`preferred_episode_index` already walks them.

### Segments: IntroDB

`GET https://api.introdb.app/segments?imdb_id=tt0903747&season=1&episode=2`, or `&is_movie=true` for a movie. Reading
needs no key. The real answer on 2026-12-30, shortened:

```json
{"intro": {"start_ms": 314500, "end_ms": 331000, "confidence": 1, "submission_count": 5},
 "recap": null,
 "outro": {"start_ms": 2843000, "end_ms": 2901000, "confidence": 1, "submission_count": 1},
 "post_credits": null}
```

- `outro` becomes `Credits`. If `post_credits` is set, its `start_ms` becomes the end of the credits. It was null in the
  answer above, so its shape is assumed to match the others.
- Ask only when the id is `tt` and 7 or 8 digits and, for a series, season and episode are 1 or more.
- Drop a segment when it starts below 0, ends before it starts, or starts past the end of the file. Drop an intro or
  recap shorter than 10 s or longer than 5 minutes.
- A failure or a bad answer means no segments. It is logged without the title and never shown.
- **Licence:** the data is under the ODbL. About must say: "Contains data from IntroDB (introdb.app), available under the
  ODbL."
- **Privacy:** each request tells IntroDB which title is being watched. No request is made while the setting is off.

Times come from other people's copies. A different cut of the episode will be off, and nothing in the answer reveals
that. This is why skipping is never automatic.

### `app/src/skip.rs`, new

The complete state machine is in the appendix. It has no drawing, network or player types, so it is tested on the
desktop.

### `app/src/controls.rs`

- `Overlay` gets `prompts: Prompts`, `prompt_fade: Fade`, `next: Option<NextEpisode>`, `lookup: Lookup`,
  `play_next: bool` and `touched: bool` (any key was pressed).
- `FOCUS_PROMPT: usize = 4`. It is reached only by Up from the line. Left and Right among the options still stop at
  `FOCUS_STATS`.
- `tick` builds `Now` and calls `prompts.tick`:
  - `open`: `mode != Hidden`, a picker is open, or paused
  - `busy`: `ctrl.loading` or `seek.is_some()`
  - `true` means dirty. When the prompt left by itself, also set `closed_at`.
  - During the countdown, set dirty when `(left_ms + 999) / 1000` changes.
- `on_key`, hidden: OK asks `prompts.ok(now)` before pausing. The four skip keys call `prompts.spend()`.
- `on_key`, on `FOCUS_PROMPT`: OK takes `prompts.due()`, then calls `spend()` and `hide_controls`.
- `back_step`: `prompts.back()` goes between cancelling a jump and closing stats, only when `mode == Hidden`. For the
  card, and only if the next episode would have started, set the note "Will stop at the end".
- Taking `Offer::Skip`: create the `SeekState` with `target: to_ms` and call `send_seek_now`. Landing, the chip and
  "Couldn't jump" then work as they do now.
- Taking `Offer::Next`: set `play_next` and return `true`, which stops the session.
- `drawn`, `hide` and the visibility test in `tick` must all include the prompt, or its last frame stays on screen.

**Trap: the line.** `view()` sets `show_line` for any sent seek, so an intro skip would bring up the line. Add
`quiet: bool` to `SeekState`, set it here, and keep `show_line` false while it is set.

### `app/src/lamplight.rs`

`ControlsView` gets `prompt: Option<PromptView>`: the offer, `lit`, `lookup`, the seconds left, the next episode and the
alpha.

- It is set when `prompts.shown()`, or when the controls are open without a track list and `prompts.due()` has an offer.
- The seconds are set only when `prompts.advance` is on and 10 s or less are left.

Add `draw_player_prompt(p, view, hdr)`, called at the end of the non-starting branch of `draw_controls`, before
the centre note. It uses `player_smoke`, `p.rect`, `text_vcenter`, `wrap_lines`, `player_dots` and the existing
`FastForward`, `Next` and `Alert` icons.

### `app/src/s2.rs` and `crates/play-uri`

- `PlayProgress` gets `end: PlayEnd`: `Stopped` (default), `Ended`, or `Next { by_itself: bool }`. OK on the card gives
  `Next { by_itself: false }`. The end of the file gives `Next { by_itself: true }` when `prompts.advances()`, else
  `Ended`.
- `uriprobe.rs` already sets `facts.eos_ev`. `UriSession` needs a public `ended() -> bool` that returns it. Do not infer
  the end from the position: a failed source also returns `Ok` today.
- `play_in_window` takes `&Shared`, to hand segments to the overlay when they arrive and to start the source lookup.
- Start that lookup 30 s before the card is due, not at the start of the episode: stream answers are cached for 3
  minutes. A longer wait still works, it only asks again.

**Trap: watched.** `record_progress` marks an episode finished at 95%, or within 10 s of its end. Leaving at the start of
long credits can miss both, and the episode would stay in Continue watching. For `Next` and `Ended`, report the duration
as the position.

### `app/src/torbox_ui.rs`, `wayland.rs`, `prefs.rs`

- After `playback_finished`, `wayland.rs` calls `play_episode(shared, id, label)` for `Next`.
- Count the `by_itself` starts in `TorBoxModel`. Reset the count when `touched` is set or the viewer starts something.
  `Prompts::advance` is the setting and a count below 3.
- Settings gets two rows: **Skip prompts: On / Off** and **Play next episode: On / Off**.

**Trap: a race.** Do not build `play_episode` from `lookup_episode` then `queue_play`. The first clears `auto_play` and
starts a thread. With a cached answer that thread can finish before `queue_play` runs, and nothing plays. Set
`auto_play = true` under the same lock that starts the lookup.

**Trap: settings.** `set_motion_mode` writes a new `Prefs` holding only the motion mode, so it would erase the two new
settings. Load, change one field, save. `settings_labels` also returns a fixed list per combination: build a `Vec`
instead.

### Order

1. `skip.rs` with its tests
2. Segments, pill, keys. Useful on its own
3. `PlayEnd`, `ended()`, the watched fix
4. Next episode: lookup, card, `play_episode`
5. Settings rows, the IntroDB credit, three in a row

## 12. To check on the TV

- **Where subtitles really are.** The box in section 4 is an assumption. Three lines, or a large size, could reach a
  card. If they do, raise the shared bottom edge from 872 to 816.
- Whether the end-of-stream event arrives on every source, and how long before it the position stops.
- How far a seek lands from the intro's end. Up to 1.5 s early is tested and does not offer the skip again.
- What shows between two episodes. Detail may flash for a frame or two.
- That Detail's highlighted episode follows when the next one starts by itself.

Not covered: adverts inside a file. There is no source for where they are.

## 13. Questions

1. **IntroDB on by default?** Recommended: yes, with the Settings row and the credit. It does tell an outside service
   which title is being watched, so this is your call.
2. **Play next episode on by default?** Recommended: yes. It is announced, Back stops it, and it gives up after three.

## Appendix: `app/src/skip.rs`

Compiled and tested on its own outside the repository. It has not been run in the app or on the TV.

```rust
use std::time::{Duration, Instant};

const SETTLE: Duration = Duration::from_secs(1);
const OFFER: Duration = Duration::from_secs(8);
/// OK keeps its ordinary job this long after the prompt lights: the press was meant for the film.
const OK_GUARD: Duration = Duration::from_millis(500);
const MIN_LEFT_MS: i64 = 5_000;
const TAIL_MS: i64 = 20_000;
const STAY_MS: i64 = 25_000;
const COUNTDOWN_MS: i64 = 10_000;
const STORY_AFTER_MS: i64 = 10_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SegmentKind {
    Intro,
    Recap,
    Credits,
}

/// `end_ms: None` runs to the end of the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Segment {
    pub kind: SegmentKind,
    pub start_ms: i64,
    pub end_ms: Option<i64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Offer {
    Skip { kind: SegmentKind, to_ms: i64 },
    Next,
}

/// The next episode's source lookup.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lookup {
    Finding,
    Ready,
    Missing,
}

/// What the player is doing this tick.
#[derive(Clone, Copy, Debug)]
pub struct Now {
    pub at: Instant,
    pub pos_ms: i64,
    pub duration_ms: Option<i64>,
    /// Controls, rest pill or track list are up, or playback is paused.
    pub open: bool,
    /// Loading, or a jump is in flight.
    pub busy: bool,
    pub lookup: Lookup,
}

pub struct Prompts {
    segments: Vec<Segment>,
    has_next: bool,
    /// The Settings switch, and fewer than three episodes started by themselves in a row.
    pub advance: bool,
    due: Option<Offer>,
    settle_from: Option<Instant>,
    shown_at: Option<Instant>,
    lit_at: Option<Instant>,
    spent: bool,
    refused: bool,
    announced: bool,
}

impl Prompts {
    pub fn new(segments: Vec<Segment>, has_next: bool, advance: bool) -> Self {
        Self {
            segments,
            has_next,
            advance,
            due: None,
            settle_from: None,
            shown_at: None,
            lit_at: None,
            spent: false,
            refused: false,
            announced: false,
        }
    }

    /// The provider answers after playback has started.
    pub fn set_segments(&mut self, segments: Vec<Segment>) {
        self.segments = segments;
    }

    fn due_at(&self, pos: i64, duration: Option<i64>) -> Option<Offer> {
        let to_the_end = |end: Option<i64>| match (end, duration) {
            (None, _) => true,
            (Some(end), Some(length)) => end >= length - STORY_AFTER_MS,
            (Some(_), None) => false,
        };
        for s in &self.segments {
            if pos < s.start_ms || s.end_ms.is_some_and(|end| pos >= end) {
                continue;
            }
            if s.kind == SegmentKind::Credits && to_the_end(s.end_ms) {
                return self.has_next.then_some(Offer::Next);
            }
            if let Some(to_ms) = s.end_ms {
                return Some(Offer::Skip {
                    kind: s.kind,
                    to_ms,
                });
            }
        }
        let tail = duration.is_some_and(|length| pos >= length - TAIL_MS);
        (tail && self.has_next).then_some(Offer::Next)
    }

    /// Returns true when the picture must be redrawn.
    pub fn tick(&mut self, now: Now) -> bool {
        let before = (self.due, self.shown_at.is_some(), self.lit_at.is_some());
        let due = self.due_at(now.pos_ms, now.duration_ms);
        if due != self.due {
            self.due = due;
            self.settle_from = None;
            self.shown_at = None;
            self.spent = false;
            self.refused = false;
        }
        let left = match (due, now.duration_ms) {
            (Some(Offer::Skip { to_ms, .. }), _) => to_ms - now.pos_ms,
            (Some(Offer::Next), Some(length)) => length - now.pos_ms,
            _ => i64::MAX,
        };
        let next = due == Some(Offer::Next);
        let has_source = now.lookup != Lookup::Missing;
        if due.is_none() || now.open {
            self.shown_at = None;
            self.spent |= now.open;
            self.settle_from = None;
        } else if let Some(shown) = self.shown_at {
            let stays = next && has_source && left <= STAY_MS;
            if !stays && now.at.duration_since(shown) >= OFFER {
                self.shown_at = None;
                self.spent = true;
            }
        } else if now.busy {
            self.settle_from = None;
        } else {
            let settled = *self.settle_from.get_or_insert(now.at);
            let counting = next && has_source && self.advance && left <= COUNTDOWN_MS;
            let fresh = !self.spent && left >= MIN_LEFT_MS;
            if !self.refused && (fresh || counting) && now.at.duration_since(settled) >= SETTLE {
                self.shown_at = Some(now.at);
            }
        }
        self.announced |= next && (self.shown_at.is_some() || now.open);
        let lit = self.shown_at.is_some() && (!next || now.lookup == Lookup::Ready);
        self.lit_at = lit.then(|| self.lit_at.unwrap_or(now.at));
        before != (self.due, self.shown_at.is_some(), self.lit_at.is_some())
    }

    /// What there is to offer, for the open controls. `shown` says if it is up without them.
    pub fn due(&self) -> Option<Offer> {
        self.due
    }

    pub fn shown(&self) -> bool {
        self.shown_at.is_some()
    }

    pub fn lit(&self) -> bool {
        self.lit_at.is_some()
    }

    /// OK with the controls hidden. `None`: OK pauses, as always.
    pub fn ok(&mut self, at: Instant) -> Option<Offer> {
        let lit = self.lit_at?;
        if at.duration_since(lit) < OK_GUARD {
            return None;
        }
        self.spend();
        self.due
    }

    /// Back with the controls hidden. True when it closed the prompt.
    pub fn back(&mut self) -> bool {
        let was = self.shown();
        self.refused |= was;
        self.spend();
        was
    }

    /// An arrow, Rewind or Fast forward: they are finding their own place.
    pub fn spend(&mut self) {
        self.spent = true;
        self.shown_at = None;
        self.lit_at = None;
    }

    /// Whether the true end of the file starts the next episode.
    pub fn advances(&self) -> bool {
        self.advance && self.has_next && self.announced && !self.refused
    }
}
```

<details>
<summary>Tests</summary>

```rust
#[cfg(test)]
mod tests {
    use super::*;

    const LEN: i64 = 47 * 60_000;

    struct Sim {
        p: Prompts,
        t0: Instant,
        ms: u64,
        pos: i64,
        open: bool,
        busy: bool,
        lookup: Lookup,
    }

    impl Sim {
        fn new(segments: Vec<Segment>, next: bool, pos: i64) -> Self {
            Self {
                p: Prompts::new(segments, next, true),
                t0: Instant::now(),
                ms: 0,
                pos,
                open: false,
                busy: false,
                lookup: Lookup::Ready,
            }
        }
        fn at(&self) -> Instant {
            self.t0 + Duration::from_millis(self.ms)
        }
        fn step(&mut self) {
            let now = Now {
                at: self.at(),
                pos_ms: self.pos,
                duration_ms: Some(LEN),
                open: self.open,
                busy: self.busy,
                lookup: self.lookup,
            };
            self.p.tick(now);
        }
        /// Play for `ms`, ticking every 100 ms.
        fn play(&mut self, ms: u64) {
            for _ in 0..ms / 100 {
                self.step();
                self.ms += 100;
                self.pos += 100;
            }
            self.step();
        }
    }

    fn intro() -> Vec<Segment> {
        vec![Segment {
            kind: SegmentKind::Intro,
            start_ms: 45_000,
            end_ms: Some(115_000),
        }]
    }

    fn credits(start_ms: i64, end_ms: Option<i64>) -> Vec<Segment> {
        vec![Segment {
            kind: SegmentKind::Credits,
            start_ms,
            end_ms,
        }]
    }

    #[test]
    fn offered_after_a_second_for_eight() {
        let mut s = Sim::new(intro(), false, 44_000);
        s.play(1_500);
        assert!(!s.p.shown());
        s.play(1_000);
        assert!(s.p.shown() && s.p.lit());
        s.play(8_200);
        assert!(!s.p.shown() && s.p.due().is_some());
        s.play(20_000);
        assert!(!s.p.shown());
    }

    #[test]
    fn ok_is_a_pause_for_the_first_half_second() {
        let mut s = Sim::new(intro(), false, 45_000);
        s.play(1_000);
        assert!(s.p.shown());
        assert_eq!(s.p.ok(s.at()), None);
        s.play(600);
        assert_eq!(
            s.p.ok(s.at()),
            Some(Offer::Skip {
                kind: SegmentKind::Intro,
                to_ms: 115_000
            })
        );
        // Landing a little short of the end does not offer it again.
        s.pos = 113_500;
        s.play(1_400);
        assert!(!s.p.shown());
        assert_eq!(s.p.ok(s.at()), None);
    }

    #[test]
    fn going_back_in_from_outside_offers_again() {
        let mut s = Sim::new(intro(), false, 45_000);
        s.play(2_000);
        assert!(s.p.back());
        s.play(2_000);
        assert!(!s.p.shown());
        s.pos = 116_000;
        s.play(500);
        s.pos = 50_000;
        s.play(1_500);
        assert!(s.p.shown());
    }

    #[test]
    fn controls_use_up_the_offer_and_a_jump_only_delays_it() {
        let mut s = Sim::new(intro(), false, 45_000);
        s.busy = true;
        s.play(3_000);
        assert!(!s.p.shown());
        s.busy = false;
        s.play(1_000);
        assert!(s.p.shown());
        s.open = true;
        s.play(300);
        assert!(!s.p.shown() && s.p.due().is_some());
        s.open = false;
        s.play(3_000);
        assert!(!s.p.shown());
    }

    #[test]
    fn never_offered_for_the_last_moments() {
        let mut s = Sim::new(intro(), false, 111_000);
        s.play(5_000);
        assert!(!s.p.shown());
    }

    #[test]
    fn next_episode_shows_leaves_and_returns_to_count_down() {
        let mut s = Sim::new(credits(LEN - 60_000, None), true, LEN - 60_000);
        s.play(2_000);
        assert!(s.p.shown() && s.p.due() == Some(Offer::Next));
        s.play(10_000);
        assert!(!s.p.shown());
        s.pos = LEN - 10_000;
        s.play(1_200);
        assert!(s.p.shown() && s.p.advances());
    }

    #[test]
    fn back_on_the_card_means_no_next_episode() {
        let mut s = Sim::new(credits(LEN - 60_000, None), true, LEN - 60_000);
        s.play(2_000);
        assert!(s.p.back());
        s.pos = LEN - 9_000;
        s.play(8_000);
        assert!(!s.p.shown() && !s.p.advances());
    }

    #[test]
    fn a_scene_after_the_credits_is_never_skipped_for_the_next_episode() {
        let mut s = Sim::new(
            credits(LEN - 200_000, Some(LEN - 90_000)),
            true,
            LEN - 200_000,
        );
        s.play(2_000);
        assert_eq!(
            s.p.due(),
            Some(Offer::Skip {
                kind: SegmentKind::Credits,
                to_ms: LEN - 90_000
            })
        );
        s.pos = LEN - 60_000;
        s.play(500);
        assert_eq!(s.p.due(), None);
        s.pos = LEN - 20_000;
        s.play(1_500);
        assert!(s.p.shown() && s.p.due() == Some(Offer::Next));
        s.play(15_000);
        assert!(s.p.shown());
    }

    #[test]
    fn nothing_next_and_nothing_after_draws_nothing() {
        let mut s = Sim::new(credits(LEN - 60_000, None), false, LEN - 60_000);
        s.play(50_000);
        assert!(!s.p.shown() && s.p.due().is_none() && !s.p.advances());
    }

    #[test]
    fn a_card_without_a_source_is_not_lit_and_ok_pauses() {
        let mut s = Sim::new(credits(LEN - 60_000, None), true, LEN - 60_000);
        s.lookup = Lookup::Finding;
        s.play(3_000);
        assert!(s.p.shown() && !s.p.lit());
        assert_eq!(s.p.ok(s.at()), None);
        s.lookup = Lookup::Ready;
        s.play(200);
        assert!(s.p.lit());
        assert_eq!(s.p.ok(s.at()), None);
        s.play(600);
        assert_eq!(s.p.ok(s.at()), Some(Offer::Next));
    }

    #[test]
    fn no_source_shows_once_and_never_counts_down() {
        let mut s = Sim::new(credits(LEN - 60_000, None), true, LEN - 60_000);
        s.lookup = Lookup::Missing;
        s.play(2_000);
        assert!(s.p.shown() && !s.p.lit());
        s.play(8_000);
        assert!(!s.p.shown());
        s.pos = LEN - 10_000;
        s.play(5_000);
        assert!(!s.p.shown());
    }

    #[test]
    fn segments_that_arrive_late_still_count() {
        let mut s = Sim::new(Vec::new(), false, 50_000);
        s.play(3_000);
        assert!(!s.p.shown());
        s.p.set_segments(intro());
        s.play(1_200);
        assert!(s.p.shown());
    }
}
```

</details>
