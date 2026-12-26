# Playback controls v3, and stats

Status: **implemented in the app (2026-12-26), host-verified by build/clippy/tests; TV visual check pending.**
Code references are to `d62e4d8`; the implementation is in `app/src/controls.rs`, `app/src/lamplight.rs`
(player_glass / player_groove / player_tape / draw_player_* / draw_stats_*), `app/src/s2.rs`,
`app/src/torbox_ui.rs`, `crates/play-uri` stats fields and `app/build.rs` version. This replaces the
layout and states in `PLAYBACK-CONTROLS-DESIGN.md`; its hold-to-seek steps and motion curves still
apply where this page does not change them. Implemented: the 150 s release-grace fix (now measured
from stop), the full sheet/strip/paused-pill/picker redesign, stats off→bar→full, the Source says/TV
is playing panel with contrast warnings and buffer graph, the privacy-safe link host/format, speed/
version/TV rows, waits/count stats, and the four state-machine faults. Still on the list: the failure
sheet with retry/other sources, typed refusal codes (notices now render "Couldn't …" with alert),
pointer control during playback, and TV checks.

> **Fix first: playback stops after 150 seconds.** In `app/src/s2.rs:338`, `elapsed >= RELEASE_GRACE` is
> measured from the start of the session and does not check `stop_sent`. Reading the code, every session is
> dropped at 2 min 30 s with "timed out waiting for release". Record a `stopped_at: Instant` when the stop is
> sent, or when `session.is_done()` first turns true, and measure the 150 s from there.

## 1. The idea

**The player is the Detail sheet, lowered.** Same margins, same bottom edge, same glass, and Pause sits exactly
where Play was. You press Play on Detail, the picture opens, and the key under your thumb has not moved.

- One sheet, 232 px high, holds everything. The picture above it is untouched: no fade, no floating title.
- **Fire** is where the remote is. **Cream** is what is in use. Both mean what they mean on Detail.
- The words beside the keys always say what is happening now.
- Stats are a separate layer at the top. They can stay up while the controls come and go.

| v2 today | v3 |
|---|---|
| Black fade over the lower 54% of the picture | One sheet over 19% of the screen |
| Keys centred, tracks far right, status far left | One row, read left to right |
| Icon-only track buttons | Buttons say what is playing: "English 5.1", "Off" |
| Focus enters on the middle of three keys | Focus enters at the left, on Play/Pause, as on Detail |
| Quick skip and loading fade 31% of the screen | A 92 px strip, 8% |
| Paused and left alone: line, title and times over a fade | One small pill, 1% |

## 2. Mockup map

All in `docs/mockups/`, prefix `playback-v3-`.

| File | Shows | Fire is on |
|---|---|---|
| `paused` | Paused, sheet open | Play |
| `playing` | Playing, buffered band, subtitles on | Pause |
| `playing-loading` | Loading with the sheet open, over a white frame | Forward 30 |
| `loading` | Loading while the sheet is hidden | none |
| `line-focus` | Remote on the line | The line |
| `scrub` | Choosing a new place | The line |
| `skip` | Left/Right while hidden | The line |
| `paused-rest` | Paused and left alone | none |
| `unknown-length` | Length not known | Pause |
| `audio`, `subtitles` | Track pickers | A track |
| `stats-bar` | Compact stats alone | none |
| `stats-bar-controls` | Compact stats with controls | Stats |
| `stats-full` | All stats alone | none |
| `stats-full-everything` | All stats, controls and picker: the most crowded screen possible | A track |
| `refused` | The TV refused a jump | Pause |
| `stopped` | The source failed | Try again |
| `states` | Every key, line and message | n/a |

```
python docs/mockups/make_playback_v3_mockups.py           # all, then the checks
python docs/mockups/make_playback_v3_mockups.py stats     # names containing "stats"
python docs/mockups/make_playback_v3_mockups.py --check   # contrast, overlap, margins, text size, fill
```

Backdrops stand in for film frames and are cached outside the repository. Every track, size, host and stat
shown is made up.

## 3. Layout (1920 x 1080)

Text y values are centre lines, for `text_vcenter`. Smallest text is 24.

### Sheet

| Part | Position | Style |
|---|---|---|
| Sheet | 96, 800, 1728 x 232, radius 32 | Section 4 |
| Title | 136, y 844, at most 760 wide | Bold 34 CREAM, ellipsis |
| Facts | 26 after the title, y 844, stops 40 before the clock | Medium 26 SAND, ellipsis |
| Ends | right edge 1784, y 844 | Bold 26 CREAM. Omit when the length is not known |
| Clock | 24 left of Ends | Medium 26 SAND |
| Line | 136..1784, centre y 892 | 10 high; 20 when focused or scrubbing |
| Play / Pause | 136, 940, 200 x 68, radius 34 | Icon 34, bold 30 |
| Back 10, Forward 30 | 352 and 436, 940, 68 x 68 | Icon 56, number bold 24 |
| Words | 536, y 960 and 993 | Bold 28 CREAM, medium 26 SAND |
| Audio | 1072, 940, 296 x 68 | Icon 34, bold 26, ellipsis |
| Subtitles | 1384, 940, 232 x 68 | Same |
| Stats | 1632, 940, 152 x 68 | Same, `Icon::Info` |

Running times use the fixed-width digit cells from v2, so they do not shuffle.

### Other panes

| Part | Position |
|---|---|
| Strip (skip, loading) | 96, 940, 1728 x 92, radius 32. Text centre 986. Line 440..1540 |
| Paused pill | 96, 964, 68 high, width to fit |
| Picker | 1104, bottom 784, 720 wide. 76 header, rows 68 high every 76, 12 below. At most 6 rows, then it scrolls |
| Stats bar | 96, 36, 1728 x 76, radius 38: the Detail top bar's rect |
| Stats panel | 96, 36, 760 x 718, radius 32 |

The panel ends at y 754 and x 856, so it never touches the sheet, strip or picker.

## 4. Look

**Glass.** Write one `player_glass`. It is the colour mix of `sheet_glass` (`lamplight.rs:4057`) with 0.03
added to the top colour, more opaque because video moves behind it, and without the shadow and lift passes.

| | Top alpha | Bottom alpha |
|---|---|---|
| SDR | 0.90 | 0.94 |
| HDR | 0.96 | 0.976 |

One `rect_rimmed_w`, rim `(1.0, 0.94, 0.86)` at 0.12, 0.30 along the top, 1.4 px. Use `view.tint`, not the
thread-local.

**Keys**

| State | Paint |
|---|---|
| Resting | RIM 0.10 to 0.06 (Play/Pause 0.16 to 0.10), 1.4 px ring at 0.13, CREAM ink |
| Remote is here | Solid Fire, INK, Fire glow blur 26, down 4, 0.30 |
| In use | Resting plus a 3 px CREAM ring: an open picker's button, or Stats while stats show |
| Unavailable | RIM 0.03, ink CREAM 0.36. The arrows skip it |

If a key is both focused and in use, Fire wins. There is never more than one Fire.

**Line.** Groove `(0.030, 0.016, 0.034)` at 0.80; buffered CREAM 0.30; played CREAM rising in brightness to the
playhead. The playhead is a CREAM bead, or a Fire lamp when the remote is on the line. While choosing a place, a
CREAM notch marks where the film really is, and the stretch between is Fire.

**Pictures behind.** Lowest text contrast over a full-white frame: 5.6:1 in SDR, 4.7:1 with the HDR settings.
Tint, colour and size never carry a meaning alone.

## 5. States

`Mode` keeps its five names. Stats are not a mode; they are a second field.

| Mode | Draws | Ends |
|---|---|---|
| Hidden | Nothing, or stats alone | Any key |
| Full | Sheet, and a picker if open | 4 s without a key while playing |
| Scrub | Sheet with target time, line and two hints | OK, Back, or 8 s (cancels) |
| Peek | Strip | 1.2 s after the jump is sent, or 300 ms after loading ends |
| Settled | Paused pill | Any key |

- **Opening.** Full for 4 s from the first picture, focus on Pause. Before that the words read "Starting", the
  skip, line and track keys are unavailable, and Back stops.
- **Paused.** Full for 6 s, then Settled.
- **Loading.** Shown after 400 ms. If the sheet is open only the words and the sweep change; focus stays put. If
  it is hidden, the strip appears.
- **Length not known.** One-minute ticks move under a bead that stops in the middle. No Ends, no "left". The
  app cannot tell a live stream from a missing length, so it never says "Live".
- **Ended.** Straight back to Detail, as today.

### Words

| Situation | First line | Second line |
|---|---|---|
| Playing | 1:12:40 | 1:33:26 left |
| Paused | Paused at 1:12:40 | 1:33:26 left |
| Loading | Loading 40% (no number if none is given) | 1:12:40 · 1:33:26 left |
| Starting | Starting | 4K Dolby Vision |
| No length | 31:20 | Length not known |
| Refused, 4 s | Couldn't jump | Still at 1:12:40 |
| Refused, 4 s | Couldn't pause / Couldn't play | Still playing / Still paused |
| Refused, 4 s | Couldn't change audio / subtitles | Still English 5.1 / Still off |

A refusal shows the alert icon in STAR, never red, and never the service's own text.

### When the source fails

Today any failure returns to Detail as if the film had finished, because `play_session` returns `Ok`. Instead,
keep the sheet over black:

- "This source stopped playing", with "TV error 204" when there is a code. If it never started: "This source
  didn't start".
- **Try again** (focused): same link, from the last position. If it fails again within 10 s, focus starts on
  Other sources instead.
- **Other sources**: Detail, with its source list focused.
- Back: Detail.

## 6. Remote

| Key | Hidden | Full, on a key | Full, on the line | Scrub | Picker |
|---|---|---|---|---|---|
| OK | Show | Press it | Play or pause | Jump | Use track, close |
| Left / Right | Skip -10 / +30 s | Move along the row | Start scrubbing | Move | nothing |
| Up | Show | To the line | nothing | nothing | Up |
| Down | Show | Hide | To the last key used | nothing | Down |
| Play, Pause, PlayPause | Do it, show | Do it | Do it | v2 rules | Do it |
| Rewind / FastForward | Skip | Skip | Start scrubbing | Move 30 s | nothing |
| Audio / Subtitles | Open that picker | Same | Same | Cancel, open | Switch picker |
| Info | Next stats size | Same | Same | nothing | Same |
| Stop | Stop | Stop | Stop | Stop | Stop |

Row order: Play, Back 10, Forward 30, Audio, Subtitles, Stats. It stops at both ends.
From Settled, OK plays at once; other keys behave as in Hidden.

### Back closes one thing at a time

1. A picker, or an unfinished scrub or skip
2. Stats
3. The controls
4. Stop playback

**Against accidental stops**

- Back does nothing for 600 ms after anything closes, whether you closed it or it timed out. This covers
  pressing Back just as the sheet disappears.
- One press closes one thing. A held Back counts once.
- With stats open alone, Back closes stats, not the film.
- Stopping saves the position, so a mistake costs one press on Resume.

### Pointer

Cheap to draw, but not wired: `play_session` never calls `take_pointer_events`. Move the event match in
`wayland.rs:131-163` to a shared function and call it from both loops. This may also fix a fault: from reading
the code, clicks made during a film stay queued and reach Detail afterwards. Not tested.

| Action | Result |
|---|---|
| Move | Shows the sheet, focuses what is under it |
| Click a key or track | OK |
| Click the line (y 862..922) | Jump there |
| Click the stats bar or panel | Next stats size |
| Click the picture | Show or hide the sheet. Never pauses |
| Wheel | Moves through a picker |

Draw the cursor inside the same frame, at most 30 frames a second, only while it moves.

## 7. Stats

**The useful question is "am I getting what the source promised?"** So the panel puts *Source says* beside *TV is
playing*, and marks a difference. This would have made the Matroska problem, Dolby Vision playing as HDR10,
visible at a glance.

### Opening and closing

The Stats key cycles **off, bar, full, off**. Focus stays on it, so OK, OK shows everything. The Info key does
the same from anywhere, but many Magic Remotes have no Info key and webOS may keep it, so nothing depends on it.
Stats stay when the controls hide, and start off for each new title.

### Bar

Five values at x 136, 452, 948, 1240 and right-aligned at 1784; label medium 24 SAND, value bold 26 CREAM:
**Picture, Colour, Sound, Buffer, Waits**.

### Panel

Label x 128, *Source says* x 280 (216 wide), *TV is playing* x 504..824. All 24 px; "Stats" is bold 28.

| Block | Rows, centre y |
|---|---|
| Header | 79 |
| Compare | Picture 117, Colour 152, Frame rate 187, Sound 222, Size 257, Bitrate 292 |
| Buffer | Buffer 344, Waits 379, graph 504..824 with its base at 389 |
| Session | State 431, Position 466, Start 501, Last jump 536 |
| Tracks | Audio 588, Subtitles 623 |
| Where | Link host 675, TV 710 |

Rules at 316, 403, 560 and 647. The graph is 40 bars, one per second, 58 px for 60 s or more. Bars under 3 s are
STAR.

### Fields: what exists

**A. Ready in `ControlState` now**

| Row | Field | Format |
|---|---|---|
| Picture | `video.width`, `video.height` | 3840 × 1608 |
| Colour | `video.hdr_type` | HDR10, HLG, Dolby Vision, SDR |
| Frame rate | `video.frame_rate` | 23.976 fps: three decimals, trailing zeros removed |
| Sound | `audio_tracks[selected_audio]` `.codec`, `.channels` | Dolby Digital Plus 5.1 |
| Buffer | `buffered_end_ms - reported_position_ms`, never below 0 | 42 s ahead; from 120 s, "3 min ahead" |
| State | `ready`, `paused`, `loading`, `buffer_percent`, `seek_target_ms` | Starting, Playing, Paused, Loading 40%, Jumping |
| Position | `reported_position_ms`, `duration_ms` | 1:12:40 of 2:46:06 |
| Audio | `selected_audio`, `audio_tracks.len()`, `.language` | Track 1 of 4, English |
| Subtitles | `subtitles_enabled`, `selected_subtitle`, `subtitle_tracks.len()` | Off, 5 available |

Resolution, frame rate and HDR type have been seen on this TV (`S2-PLAYBACK.md`).

**B. Parsed, but this TV may never send it**

| Field | What is known | Show |
|---|---|---|
| `video.codec` | Absent from the captured `videoInfo` | After the resolution, only if it arrives |
| `instant_bitrate_bps`, `total_bitrate_bps` | From `streamingInfo`, not seen in our TV notes. Whole numbers only: `as_u64` drops `2000000.5` | Bitrate, *TV is playing*: "18.4 Mb/s". Otherwise "Not reported" |
| `video.current_bitrate`, `content_bitrate` | Test payloads only | Same row, if the above is absent |
| `video.bit_rate` | Captured as `120` for a 720p stream. **Unit unknown** | Do not show until the unit is proven |

**C. The app can work it out** (`controls.rs`, no engine change)

| Row | How |
|---|---|
| Buffer graph | A `[u8; 40]` ring, sampled when the displayed second changes |
| Start | Session open to the first `reported_position_ms`: "3.2 s" |
| Last jump | Seek sent to `override_target` landing: "0.8 s". "–" if it timed out |
| Bitrate, *Source says* | Size x 8 / `duration_ms`, always with the word "average". Needs the TV's own length |

**D. `[needs plumbing]`**

| Row | Where to get it |
|---|---|
| *Source says*: picture, colour, sound, size | `now_playing_for` (`torbox_ui.rs:149`) already has `StreamFacts` and flattens it to text. Add `source: StreamFacts` to `NowPlaying`, with `release` emptied |
| Waits | `buffering_count` and `buffering_ms` also count the first load and every jump. In `observe_tracks` (`uriprobe_drive.rs:619`), count only when a position has been reported and no seek is pending or landed under 2 s ago |
| Link host, file type | In `make_play_request`, from the URL, using the rule below. Add `link_host`, `container` to `NowPlaying` |
| TV | `device::info().release`, already read in `s2.rs:266` |
| Nuvio version | `CARGO_PKG_VERSION` is `0.0.0`. The real one is in `pkg/appinfo.json`; read it at build time |
| Failure reason and code | `UriProbe.facts.ended` is private. Add a public `EndReason` and `UriSession::end_reason()` |
| Refusals | `ControlState.error` is one text and is never read by the app. Add a typed `failed: Option<(u32, ControlKind)>`, set in `handle_control_reply` |

**E. Not available. Do not show, and do not estimate**

Dropped frames, decoder frame rate, decode time, codec profile, Dolby Vision profile, network speed for a direct
file, panel refresh rate. Nothing we parse carries them. The addon's name is not kept either: the app stores only
its address, which can contain a key.

### Missing and long values

- *Source says* unknown: "–". `StreamFacts` writes "SDR" when a name has no HDR tag; that is a guess, so show "–".
- *TV is playing* unknown: "–" for the first 5 s of playback, then "Not reported" in SAND.
- Rows never disappear, so nothing jumps.
- Values end in an ellipsis at the column edge. For a host, trim from the left: the end identifies it.

**Alert icon.** Only on Colour, when the source says Dolby Vision, HDR10 or HLG and the TV reports another value;
and on Picture, when the TV's width falls in a lower class than the label. Not for HDR10+ until we know what the
TV reports, and not for Atmos, which the codec name cannot confirm.

### Privacy

Show only the host and a file type. Never the path, query, user name, password, port or file name: debrid keys
and addon settings live in the path.

1. Parse the URL. If that fails, show "–".
2. Keep the host only. If it is an IP address, show "Local address" or "IP address".
3. If any label is over 32 characters, replace it with "…". It may be a token.
4. File type only from a fixed list: MKV, MP4, HLS, TS, AVI, WEBM.

Do this once in `torbox_ui.rs`. The overlay never receives the URL. "Link host" is where the app sent the TV; the
TV may be redirected and does not tell us.

### Refresh

Redraw when the displayed second changes: the frame the clock already causes. While paused, only when a value
changes. Stats alone cost one frame a second; off, nothing.

**OLED.** Move stats and the paused pill 2 px every minute, within 6 px. After 2 minutes paused without a key, dim
both to 45%. Any key restores them.

## 8. HDR and transparency

Rules for `play_session` (`s2.rs:360-385`):

1. Stats, sheet, picker and cursor are drawn in **one** pass: `frame_begin`, clear, one `output_gain` around all
   of it, `straighten_surface(true)`, swap. Never a second swap or a second gain for stats.
2. Choose HDR once per frame: `ctrl.video.hdr_type` when known, otherwise `NowPlaying.hdr`. When it changes, all
   panes change in the same frame. Do not animate it.
3. `NowPlaying.hdr` misses HLG today (`torbox_ui.rs:178` looks for "hdr" and "dolby"). Rule 2 covers it once
   `videoInfo` arrives; fix the label test too.
4. `Frame::ClearOnce` only when the mode is Hidden **and** stats are off. `tick` returns early for Hidden, so this
   check must come first or stats will vanish with the controls.
5. `overlay.hide()` at stop turns stats off too, so the last frame before the plane is released is empty.
6. Fade each pane with `Painter::alpha`. No full-screen black layer, except behind the failure sheet.

## 9. Cost

Counted from the shapes drawn. **Not measured on the TV.** The time is the alpha-conversion pass only, scaled from
the full-screen figure in `straighten.rs` (50 to 40 fps, about 2.4 ms per megapixel).

| Screen | Filled | Converted | Conversion |
|---|---|---|---|
| v2, full overlay | 1.60 MP | 0.24 MP | 0.6 ms |
| **v3 sheet** | 0.75 MP | 0.41 MP | 1.0 ms |
| Strip | 0.22 to 0.27 MP | 0.17 MP | 0.4 ms |
| Stats bar alone | 0.21 MP | 0.14 MP | 0.3 ms |
| Stats panel alone | 0.85 MP | 0.55 MP | 1.3 ms |
| Sheet and picker | up to 1.82 MP | 0.81 MP | 1.9 ms |
| Everything open | 2.36 MP | 1.25 MP | 3.0 ms |

The sheet fills half as much as v2 but converts more, because v2's fade is pure black and skips that pass.
**Everything open is over the 2 ms goal.** It is drawn once a second while nothing moves. If it stutters, show the
bar instead of the panel while a picker is open.

- No blur, no new shader, no texture beyond icons and text.
- Cap the loading sweep at 30 fps. Today it redraws on every 10 ms tick.
- Build stats strings once a second, not per frame.

## 10. Building it

**`app/src/s2.rs`**: the 150 s fix; pointer events; section 8; return an outcome (`Stopped`, `Ended`,
`Failed { code, started }`) instead of `Ok` for everything; the failure sheet's own small loop after release.

**`app/src/controls.rs`**

- Focus order `PLAY, BACK10, FORWARD30, AUDIO, SUBTITLES, STATS, LINE`. Several places compare these as numbers
  (`<= FOCUS_FORWARD30`, `.min(FOCUS_FORWARD30)`); let Down return to any key.
- Add `stats: Stats { Off, Bar, Full }`, the ring, start and jump timers, and `closed_at` for the 600 ms guard.
- Faults to fix on the way, all found by reading:
  - Repeated presses on the skip keys start from the reported position, so quick presses do not add up. Start from
    `override_target` when there is one.
  - `limit_ms` uses only the metadata length. Series have none, so a jump can pass the end. Use
    `ctrl.duration_ms` first.
  - `Overlay.paused` is never corrected when the TV refuses. Read `ctrl.paused`.
  - Holding Left or Right while hidden never repeats, because `held` is set only when scrubbing.

**`app/src/lamplight.rs`**: `player_glass`, `draw_player_sheet`, `draw_player_strip`, `draw_player_picker`,
`draw_stats_bar`, `draw_stats_panel`. Reuse `audio_track_label`'s parts, with spelled-out codec names. Delete
`controls_fade`, `video_glass` and `draw_controls_legacy` when unused.

**`crates/play-uri`**: end reason, typed refusals, the Waits rule. **`app/src/torbox_ui.rs`**: section 7D.

**Order**

1. The 150 s fix, alone.
2. Sheet, strip, pill and pickers on the present data, with the four faults.
3. Stats from groups A and C.
4. Group D, then the *Source says* column.
5. Failure sheet. 6. Pointer.

**Tests**: Back order with every combination open; the 600 ms guard; stats surviving auto-hide; `ClearOnce` rules;
host cleaning with a token in the path, query, user name and a long label; each missing value.

## 11. Critique

- **The sheet is one solid block, where v2 was softer.** It hides the bottom 19% completely. In exchange the other
  81% is untouched, and text no longer depends on the scene.
- **It covers subtitles.** The TV draws them under our surface, at a place we do not control. v2 has the same
  problem. It lasts 4 s while playing.
- **Dune is orange, so Fire stands out least there.** The dark sheet and solid fill carry it.
- **Stats sits beside Subtitles and most people will never use it.** It is last in the row, so it costs nobody a
  press. It could move to Settings later, but then it could not be opened mid-film without an Info key.
- **24 px in the panel is the floor.** Fine for reading a value on purpose, not at a glance. The bar is for that.
- **The panel covers 26% of the picture, often a face.** It is chosen, not automatic, and Back removes it.

## 12. To prove on the TV

1. Whether the Info key reaches the app, and which remotes have one.
2. HDR gain and glass alpha in HDR10 and Dolby Vision, in a dark room.
3. Where the TV draws subtitles relative to y 800.
4. Which of `codec`, `streamingInfo` and `bitRate` arrive, and the unit of `bitRate`.
5. The unit of `bufferRange.endTime`. The parser guesses seconds below 86,400.
6. Real frame time with everything open.

## 13. Questions for you

1. **Should Back need two presses to stop the film?** I kept one, as now, with the 600 ms guard.
2. **Should stats stay on for the next title?** I start them off each time.
3. **Is a Stats button always in the row right**, or should Settings turn it on first?
