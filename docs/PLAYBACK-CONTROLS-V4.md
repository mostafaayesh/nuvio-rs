# Playback controls v4, and stats

Replaces the look, layout and skip behaviour of v3. Mockups: `docs/mockups/playback-v4-*.png`, made by
`docs/mockups/playback-v4_mockups.py` (script `docs/mockups/make_playback_v4_mockups.py`).

Status: **core implemented in the app, 2026-12-26** (host clippy + tests green; TV visual check pending).
Implemented in `app/src/controls.rs` (Hidden/Controls/Rest, one `SeekState` gesture with 500 ms tap / 1 s
hold send, 600 ms Back guard + "Back again to stop", Stats Off/Short/Full, Atmos claim rules) and
`app/src/lamplight.rs` (`player_smoke`, `player_line`, `player_handle`, `player_endless`, `player_clock`,
`draw_player_now/options/chip/note/picker`, `draw_stats_short`, `draw_stats_card`, `draw_starting`).
Not yet built: smoke fades, pointer support during playback, and the failed-source retry screen (needs
typed end reasons from play-uri). The "Starting" screen keeps a small upper-left title block; stats omit
TV firmware/version, track counts, position/state diagnostics and the buffer graph per section 8.

## 1. The idea

**No panel. The picture stays, and three small pieces sit along its bottom edge.**

| Complaint about v3 | v4 |
|---|---|
| Skip buttons are bad | There are none. Left and Right *are* the skip control, everywhere. The playhead shows `<` and `>`, and a chip says how far and where you land |
| Stats too big | One line that hugs its words, or one card of 616 x 312 instead of 760 x 718 |
| Tint too harsh | No tint. Exact black at 66%, Cream text, Fire only on the thing the remote is on |
| Controls cover the picture | 2.3% of the frame instead of 19.3% (`playback-v4-compare.png`) |

The title, facts, clock, "Ends" time and labelled button row are gone. You know what you are watching.

## 2. Mockup map

| File `playback-v4-` | Shows |
|---|---|
| `paused`, `paused-white`, `playing` | Controls on dark, white and mid-tone frames |
| `options` | Remote on Subtitles: only that option opens into words |
| `paused-rest` | Paused and left alone |
| `skip-forward`, `skip-back` | Tapping while the controls are hidden |
| `scrub`, `scrub-controls` | Holding, from hidden and with the controls open |
| `picker-audio`, `picker-subtitles` | Track lists |
| `stats-short`, `stats-short-controls` | One line, alone and with the controls |
| `stats-full`, `stats-atmos`, `stats-everything` | The card, the Atmos case, and the busiest screen possible |
| `stats-sound` | Every Atmos case, side by side |
| `loading`, `loading-controls`, `starting`, `unknown-length` | Waiting states |
| `refused`, `stop`, `failed` | Messages |
| `pointer` | Magic Remote pointer, with its two extra keys |
| `states` | Every part on one sheet |
| `compare` | v3 beside v4 |

## 3. Layout (1920 x 1080)

`y` for text and icons is the centre of the capitals, as in `text_vcenter`.

### Line

| Part | Geometry |
|---|---|
| Track backing | x 92..1828, y 953..967, radius 7, smoke |
| Track | x 96..1824, y 957..963, radius 3, CREAM 0.26 |
| Buffered | Same height, CREAM 0.26 on top of the track |
| Played | Same height, CREAM |
| Handle, remote on the line | Pill 104 x 32 at the playhead, black 0.94; Fire disc 20; chevrons 26 px at -32 and +32, CREAM |
| Handle, remote elsewhere | Black disc 22 at 0.72, CREAM disc 14 |
| While moving time | Handle at the target. Chevron in the direction of travel is Fire, the other CREAM 0.40. A 4 x 14 CREAM tick marks where you are. The gap between is CREAM 0.62 |

The disc is always at the true time, even at the ends, where the pill runs past the track.

### Row, y 984..1032, centre 1008

| Part | Geometry |
|---|---|
| Left pill | x 96, height 48, radius 24. Icon 28 at +28. Time bold 28 at +52. Second text medium 24 SAND, 14 later. 22 padding at the end |
| Options pill | Ends at x 1824. Three cells of 56, icons 28: Audio, Subtitles, Stats |
| Focused option | Fire, radius 24, INK. Icon at +30, name bold 26 at +54, value medium 26 after 10, 24 padding. Opens to the left; the pill's right end never moves |
| Centre chip | Centred on x 960, y 980..1036, radius 28 |

The icon in the left pill is what OK will do: pause bars while playing, a triangle while paused.

Draw times one character at a time in fixed cells (0.62 of the size per digit), so the pill does not twitch.

**Skip chip.** Amount bold 34 CREAM, landing time 28 SAND, glyph 34. The glyph is on the side you are heading for:

- Back: `◀◀ 20 s  1:12:20`
- Forward: `1:13:10  30 s ▶▶`
- One minute or more takes a sign, so it cannot be read as a clock time: `1:31:00  +18:20 ▶▶`

**Message chip.** Optional alert icon 30, words bold 28.

### Track list

x 1364..1824, bottom at 972, radius 28, 8 padding, rows of 56, at most five visible. The focused row is Fire, inset
8 and 2, radius 22. Tick at +38, name bold 26 at +66, detail medium 24 ending at -32. If there are more rows, a
3 px CREAM 0.5 scroll mark on the right edge. No heading: the open option under it is the heading.

The line and left pill are not drawn while a list is open.

### Stats

| Part | Geometry |
|---|---|
| Short | x 96, y 48..96, radius 24, bold 24, 24 padding, 40 between values with a 4 px dot |
| Full | x 96..712, y 48..360, radius 28. Columns at x 120, 258 and 456. First row y 80, step 34, plus 10 before Buffer |

## 4. Look

One surface, `player_smoke`: **black, alpha 0.66 in SDR and 0.78 in HDR.** No gradient, rim, shadow, glow or blur.

| Colour | Use |
|---|---|
| CREAM | Values, icons, played line |
| SAND | Second text, labels, *Source says* |
| FIRE with INK on it | The one thing the remote is on, and the direction of travel. Nothing else |
| CREAM 0.36 | Unavailable option |

`view.tint` is not read by any player function. The alert triangle is CREAM, not yellow, so it never looks like
focus. Smallest text is 24 px.

Lowest text contrast over a full-white frame: **5.2:1 in SDR, 4.7:1 in HDR** (with the 0.75 gain).

## 5. States

| State | Draws | Ends |
|---|---|---|
| Hidden | Nothing, or stats alone | Any key |
| Controls | Line, left pill, options | 3 s while playing on the line, 5 s on an option, 1.5 s after resuming |
| Paused | Same, triangle icon | 5 s, then rest |
| Paused, at rest | `▶ 1:12:40` only | Any key |
| Skipping, from hidden | Chip only | 800 ms after landing |
| Scrubbing | Line and chip. With controls open, everything stays and the chip is added | Same |
| Jump sent | Three dots replace the chip's arrows | Lands within 2 s of the target, or 3 s pass |
| Track list | List and options | OK, Back, or 10 s |
| Loading, 400 ms or more | `••• Loading 40%` in the left pill. No number if the TV gives none | Loading ends |
| Starting | Title, `••• Starting`, facts, over the empty video plane | First reported position |
| Length not known | A 480 px line that fades at both ends, handle fixed at x 960; "Length not known" | |
| Refused | Triangle and "Couldn't jump / pause / play / change audio / change subtitles" | 3 s |
| Nothing to choose | "No subtitles in this stream", "No other audio" | 3 s |
| Ended | Straight back to Detail | |

When playback starts, the controls do **not** appear. The picture arrives clean.

The centre holds one thing at a time: skip chip, then refusal, then "Back again to stop". A new one replaces it.
A refusal must show even when the controls are hidden.

### When the source fails

Black, flat fill. "This source stopped playing" (or "didn't start"), "TV error 204" if there is a code, then **Try
again** (focused, resumes at the last position) and **Other sources** (Detail, list focused). Back goes to Detail.
If a retry fails within 10 s, focus starts on Other sources.

This needs engine work: `play_session` returns `Ok` for failures today, and there is no public end reason.

## 6. Skipping and scrubbing

**One gesture, one rule, whether the controls are open or not.**

| You do | It does |
|---|---|
| Tap Left / Right | 10 s back / forward. Taps add up: three taps, 30 s |
| Hold | After 420 ms, every 100 ms: 10 s steps, then 30 s from 1.5 s, then 60 s from 3 s |
| Rewind / Fast forward | The same, 30 s a tap |
| Stop pressing | Jumps by itself: 500 ms after a tap, 1 s after a hold, so you can correct it |
| OK | Jumps now |
| Back | Cancels, if the jump has not been sent |

- Both directions are 10 s. v3's 10 back and 30 forward made it hard to undo an overshoot.
- From hidden, taps show only the chip. The line joins on the first repeat, or when the total reaches 60 s.
- The amount is what will really happen. Stopped by the start or end of the film, it stops growing.
- Skipping while paused stays paused.
- The amount is counted from where the gesture began. A gesture ends when its chip goes.

**Faults in v3 behind the complaint, found by reading `controls.rs`:**

1. Releasing the key calls `flush_peek` (line 531), so every tap sends its own seek. Three quick taps make the TV
   seek three times. The 500 ms wait at line 999 almost never applies.
2. Left and Right move focus along the button row when the sheet is open but skip when it is hidden. The same key
   does two things.
3. OK on a skip button seeks at once but shows no amount.

## 7. Remote

| Key | Hidden, or paused at rest | On the line | On an option | Track list |
|---|---|---|---|---|
| OK | Pause or play, show controls | Pause or play | Open it. Stats: next size | Use it, close |
| Left / Right | Skip | Skip | Move between options | nothing |
| Up | Show controls | nothing | To the line | Up |
| Down | Show controls | To the last option used | nothing | Down |
| Play, Pause, PlayPause | Do it, show controls | Do it | Do it | Do it |
| Rewind / Fast forward | Skip 30 s | Skip 30 s | Skip 30 s, focus the line | nothing |
| Audio / Subtitles keys | Open that list | Same | Same | Switch list |
| Info | Next stats size | Same | Same | Same |
| Stop | Stop | Stop | Stop | Stop |

- Controls always open on the line, so Left, Right and OK work without looking.
- Options stop at both ends. An unavailable one can be focused; OK explains why.
- During Starting, only Back, Stop and Info work.
- During a skip, Up or Down sends the jump and shows the controls.

### Back does one thing at a time

1. Closes a track list, or cancels an unsent jump
2. Closes stats
3. Hides the controls
4. Shows **"Back again to stop"** for 2.5 s
5. Stops, if pressed again in that time

- Back does nothing for 600 ms after anything closes, by hand or by itself. The message in step 4 is not a closing.
- A held Back counts once.
- Paused at rest counts as nothing open, so Back goes to step 4.
- Any other key removes the message and does its own job.
- Stop, and Back during Starting, stop at once.

### Pointer

Playback never reads pointer events today: only `wayland.rs:131` does. Its clicks may also stay queued and reach
Detail afterwards; not tested.

| Action | Result |
|---|---|
| Move | Shows the controls for 3 s after the last movement, with `-10` and `+10` either side of pause |
| Point at something | It takes the Fire focus |
| Click `-10`, pause, `+10`, an option, a row | Does it. Skips add up like taps |
| Click the line, y 930..976 | Jumps there |
| Click stats | Next size |
| Click the picture | Shows or hides the controls. Never pauses |
| Wheel | Moves through a track list |

`-10` is x 96..168, pause x 168..220, `+10` x 220..292. All targets in the row reach down to y 1048. The two keys
exist only while the cursor is visible. The first arrow press hides the cursor and removes them.

## 8. Stats

**Off, Short, Full, Off.** Change with the Stats option (OK, OK shows everything) or the Info key from anywhere. Not
every remote has an Info key, so nothing depends on it. Stats stay when the controls hide, and start off for each
title.

### Short

Picture, Colour, Sound, Buffer: `4K · HDR10 · DTS 5.1 · 42 s ahead`

- It shows **what the TV plays**. It mentions the source only when the two differ: `⚠ HDR10, not Dolby Vision`.
- Picture is a class from the TV's width: 4K from 3400, 1440p from 2400, 1080p from 1600, 720p from 1100, else the
  height, such as 576p.
- A value the TV has not sent is left out. With none at all: "Waiting for the TV".

### Full

| Row | TV plays | Source says |
|---|---|---|
| Picture | `video.width` × `height` | `source.resolution` |
| Frame rate | `video.frame_rate`, up to three decimals | – |
| Colour | `video.hdr_type` | `source.hdr`; "–" for SDR, which is only a guess |
| Sound | Codec and channels of `audio_tracks[selected_audio]` | `source.audio`, using the rule below |
| Bitrate | `instant_bitrate_bps`, `total_bitrate_bps`, then the `video` values, as `compute_stats` does now | Size x 8 / length, with "average" |
| Buffer | `42 s ahead, waited once for 2.3 s`. "3 min ahead" from 120 s. "no waits" at zero | |
| Link | Host and file type | |

- Rows never disappear, so nothing jumps. *TV plays* unknown: "–" for 5 s, then "Not reported", in SAND.
- Long values end in an ellipsis. A long host is cut from the left.
- **Removed:** size, state, position, start time, last jump, track counts, app and TV version, and the graph. The
  first ones are on the controls or in the options. The rest help debugging, not watching.

### Sound: Atmos is a claim, not a fact

"Atmos" comes from the release name. The TV reports only a codec and a channel count, and `AudioTrack` has no Atmos
field. On your TV, a stream labelled Atmos was reported as `eac3` and the TV showed no Atmos badge. So the app must
neither repeat the claim as true nor call it false.

| Source says | TV reports | Short | Full: TV plays / Source says | Triangle |
|---|---|---|---|---|
| Atmos | `eac3`, `ec-3`, `e-ac-3`, `e-ac3`, `dd+` | DD+ 5.1 Atmos not confirmed | DD+ 5.1 / Atmos, unconfirmed | No |
| Atmos | `truehd` | TrueHD 7.1 Atmos not confirmed | TrueHD 7.1 / Atmos, unconfirmed | No |
| Atmos | Any other known codec, such as `aac`, `ac3`, `dts` | AAC Stereo, not Atmos | AAC Stereo / Atmos | **Yes** |
| Atmos | Nothing, or an unknown codec | Left out, or channels only | – / Atmos | No |
| Anything else | Anything | What the TV reports | Both, as given | No |

- DD+ and TrueHD *can* carry Atmos, so there the claim is possible but unproven. The others in the table cannot, so
  the label is wrong for the selected track.
- "not confirmed" is medium 24 SAND. It is a doubt, not a fault.
- Never write "Atmos" as something the TV plays. That needs a field the TV sends and we have seen (section 12).

### Triangle elsewhere

- **Colour:** the source says Dolby Vision, HDR10 or HLG, and the TV reports another value. Not for HDR10+ until we
  know how this TV reports it.
- **Picture:** the TV's width is in a lower class than the label. Short: `⚠ 1080p, not 4K`.

### Privacy

Only the fields above. The link is a host and a type from the fixed list, cleaned by `sanitize_link_host`. Never a
path, query, user name, port, file name or release name. The overlay never receives the URL.

## 9. Motion

| Event | Motion |
|---|---|
| Appear | Fade 120 ms. No slide or scale |
| Disappear | Fade 160 ms |
| Skip chip | Appears at once: it answers a key press |
| Focus, option opening, amounts | Instant |
| Waiting dots | One step every 300 ms |
| Cursor | At most 30 frames a second, only while it moves |

**OLED.** Stats and the resting pill move 2 px every minute, within 6 px. After 2 minutes paused without a key, both
dim to 45%. Any key restores them.

## 10. HDR and cost

- Keep the present draw path: one `frame_begin`, clear, one 0.75 `output_gain` around everything in HDR, one
  `straighten_surface(true)`, one swap.
- Choose HDR from `ctrl.video.hdr_type`, else `NowPlaying.hdr`. The gain and smoke alpha change in the same frame.
- Never fill the whole surface over video. Only the failure screen does. Starting draws no fill: the plane behind it
  should be black. The mockup paints it.
- Only rounded rects, text, icons and, for an unknown length, two `grad4`.

Counted from the shapes, **not measured on the TV**. Conversion is scaled from v3's figure of about 2.4 ms a megapixel.

| Screen | Touches | Filled | Converted | Conversion |
|---|---|---|---|---|
| Controls | 2.3% | 0.12 MP | 0.05 MP | 0.1 ms |
| Skip chip | 0.8% | 0.04 MP | 0.02 MP | under 0.1 ms |
| Track list, five rows | 7.3% | 0.25 MP | 0.15 MP | 0.4 ms |
| Stats, short | 2.2% | 0.09 MP | 0.05 MP | 0.1 ms |
| Stats, full | 9.2% | 0.35 MP | 0.19 MP | 0.5 ms |
| Busiest screen | 15.4% | 0.58 MP | 0.32 MP | 0.8 ms |
| *v3 controls* | *19.3%* | *0.75 MP* | *0.41 MP* | *1.0 ms* |
| *v3 busiest* | *59.1%* | *2.36 MP* | *1.25 MP* | *3.0 ms* |

Redraws: once a second while something with a clock is visible, three a second while dots move, nothing when hidden.
v3 marks every 10 ms tick dirty while loading (`controls.rs:1047`).

## 11. Building it

### `app/src/controls.rs`

- **Focus:** `FOCUS_LINE = 0, FOCUS_AUDIO = 1, FOCUS_SUBTITLES = 2, FOCUS_STATS = 3`. Remove `FOCUS_PLAY`,
  `FOCUS_BACK10` and `FOCUS_FORWARD30`. `last_key_focus` starts at `FOCUS_AUDIO`.
- **Mode:** `Hidden, Controls, Rest`. `Scrub` and `Peek` become one field that works in any mode:

  ```rust
  struct Seek {
      origin: i64,            // position when the gesture began
      target: i64,
      last_step: Instant,
      held: bool,             // it repeated: show the line, wait 1 s instead of 500 ms
      sent: Option<Instant>,
      landed: Option<Instant>,
  }
  ```

  Replaces `scrub_target`, `peek_target`, `peek_sent_at` and `override_target`. A step after `sent` clears `sent`
  and `landed` and continues from `target`.
- **Release:** clear `held` only. Remove the `flush_peek` call at line 531. `tick` sends.
- **Loading** is a flag, not a mode. In Hidden it draws the left pill alone. Bump `dirty` when `anim_ms / 300` changes.
- **`stop_armed: Option<Instant>`** for "Back again to stop". `back_step` arms it, then returns true. Every other key
  clears it.
- **`StatsMode`:** `Off, Short, Full`.
- **`tick`:** return `ClearOnce` only when mode, stats, seek, note, `stop_armed` and loading are all empty and the
  fade has ended. The present check at line 1040 looks only at mode and stats, so a refusal while hidden is never seen.
- **Start:** `Overlay::new` begins Hidden. Starting is drawn while `first_position_at` is `None`.
- **Fade:** `shown_at` and `hiding_at`, giving one alpha for the controls. Keep drawing until the fade out ends.
- **Pointer:** `on_pointer(event, ...)`, using rects from the layout function below.
- **Remove:** `buffer_graph`, `graph_sec`, `start_latency_ms`, `last_jump_ms`, and `tint`, `title`-in-controls use.
  Keep `title` and `facts` for Starting.

### `app/src/lamplight.rs`

| New | Replaces |
|---|---|
| `player_smoke(p, r, radius, hdr)` | `player_glass` |
| `player_line`, `player_handle`, `player_endless` | `player_groove`, `player_lamp`, `player_bead`, `player_tape` |
| `player_now` | `player_words`, `player_header`, `draw_player_pill` |
| `player_options` | `player_keys`, `player_key`, `player_labelled_key` |
| `player_chip`, `player_note` | `draw_player_scrub`, `draw_player_strip` |
| `draw_player_picker`, 460 wide, 5 rows | Same name. Also change `VISIBLE` in `controls.rs:586` |
| `draw_stats_short`, `draw_stats_card` | `draw_stats_bar`, `draw_stats_panel` |
| `player_clock`, fixed digit cells | |
| `player_layout(view) -> PlayerRects` | Used by both drawing and pointer hits |

```rust
fn player_smoke(p: Painter, r: Rect, radius: f32, hdr: bool) {
    let c = [0.0, 0.0, 0.0, if hdr { 0.78 } else { 0.66 }];
    p.rect(r, radius, c, c, 0.0);
}

enum AtmosClaim { None, Unconfirmed, Wrong }

fn atmos_claim(source: &str, codec: Option<&str>) -> AtmosClaim {
    if !source.eq_ignore_ascii_case("atmos") {
        return AtmosClaim::None;
    }
    match compact_audio_codec(codec) {
        "" => AtmosClaim::None,
        "DD+" | "TrueHD" => AtmosClaim::Unconfirmed,
        _ => AtmosClaim::Wrong,
    }
}
```

Add `"dd+"` to the first arm of `compact_audio_codec`, and `"pcm" => "PCM"`. Use the short codec names in the track
list and both stats sizes.

Icons all exist: `ChevronLeft`, `Chevron`, `Rewind`, `FastForward`, `Play`, `Pause`, `Audio`, `Cc`, `Info`, `Check`,
`Alert`. No new assets.

### `app/src/s2.rs`

- Move the pointer match from `wayland.rs:131-163` into a shared function. Call it in `play_session`, pass
  `pointer::take_events()` to the overlay, and draw the cursor last in the same pass.
- Return `Stopped`, `Ended` or `Failed { code, started }`. Needs a public end reason in `crates/play-uri`. The failure
  screen runs its own small loop after the plane is released.

### Order

1. Look, line, left pill, options, and one `Seek`. This answers most of the complaint.
2. Stats, both sizes, with the Atmos rule.
3. "Back again to stop", notes while hidden, fades.
4. Pointer.
5. Failure screen.

**Tests:** three taps send one seek; Back cancels an unsent jump; a step after sending continues from the target;
clamping at both ends; Back order with everything open; the 600 ms guard; a note while hidden is drawn, then cleared;
every row of the Atmos table; each missing value.

## 12. To check on the TV

1. **Atmos.** Play a title where the TV's own badge says Atmos and one where it does not. Log the raw audio info for
   both and compare. If a field differs, v4 can say "Atmos" honestly. If not, the rule above is final.
2. Three quick taps cause one seek, and the time lands on the amount shown.
3. From the sofa, 3 m: the handle's chevrons, the 24 px stats, and Fire on Dune's orange.
4. Smoke at 0.78 over a bright HDR highlight. The mockups treat white as SDR white; a real highlight is brighter. If
   text is hard to read, raise HDR to 0.84 before adding anything else.
5. Where the TV draws subtitles. Below y 953 they collide with the controls for 3 s.
6. The plane is black during Starting.
7. The Info key reaches the app, and which remotes have one.
8. Real frame time on the busiest screen.

## 13. Critique

- **Minimal.** Strong at rest and on wide films, where the controls fall mostly in the black bar. On 16:9 the line
  still crosses the whole picture. That is the price of precise scrubbing; it lasts 3 s.
- **Skipping.** Nothing says "10 s" until you press. The chevrons hint, and the first tap explains itself. The rule is
  the same everywhere, which v3's was not.
- **Icons without words.** Audio, Subtitles and Stats are bare icons until focused. A first-time user must press Down
  to learn them.
- **Two Backs to stop** is one more press than before. It is the cost of not losing the film by accident.
- **The full card still covers 9%,** often near a face. It is chosen, one press shrinks it, and Short answers the
  usual question.
- **24 px is the floor.** Good for reading on purpose, not at a glance.
- **"Atmos not confirmed" is long.** It is the longest thing in Short, but any shorter wording says yes or no.
- **No title or end time.** If you miss "Ends 10:40", it can return as the second text while paused.

## 14. Questions

1. Is 10 s right for both directions? 15 s is a one-number change.
2. Keep two Backs to stop, or go back to one?
3. Should Detail and Starting stop saying plain "Atmos" too? They repeat the same release-name claim.
