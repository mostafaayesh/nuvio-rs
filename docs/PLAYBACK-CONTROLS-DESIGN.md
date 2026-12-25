# Playback controls: design

One line, one lamp, three keys.

This replaces the "Overlay UI", "Remote mapping" and "Holds and feedback" sections of
`PLAYBACK-CONTROLS.md`. The session API described there stays. Nothing here has been seen on the TV
yet; section 10 lists what must be.

| Mockup (`docs/mockups/`) | Shows |
|---|---|
| `controls-resting.png` | Paused 4K film, full overlay, blue tint |
| `controls-focus-back.png`, `-focus-play-pause.png`, `-focus-forward.png` | Focus on each key. Play/Pause is over a white frame, red tint |
| `controls-focus-timeline.png` | Focus on the line |
| `controls-scrubbing.png` | Choosing a new place |
| `controls-seek-peek.png` | Left/Right while the overlay is hidden |
| `controls-paused-settled.png` | Paused and left alone |
| `controls-unknown-duration.png` | Length not known: the tape |
| `controls-buffering.png`, `controls-error.png` | Loading; a refused command |
| `controls-tracks-later.png` | Room for audio, subtitles and next episode. Not in the first build |
| `controls-states.png` | Every key and line state, four tints |

Regenerate with `python docs/mockups/make_controls_mockups.py [name]` (Pillow, numpy). With no name it
also prints the contrast report. Tints are extracted from the stand-in frames with the same method as
`lamplight::extract_accent`. Film titles, facts and times are made up.

---

## 1. Principles

1. **The picture is the background.** No bar and no box around everything. A black fade makes the text
   readable; glass is used only for things you press and for the time plate.
2. **The line is the main object.** It spans the whole safe width. Everything else hangs from it.
3. **Fire marks where the arrows are, once.** Playback progress is cream. If the line is not focused,
   nothing on it is orange.
4. **Tint is ambience.** The title's colour appears in the glass and the empty part of the line, never
   in text, icons or focus.
5. **Show only what was asked for.** A quick skip shows the line, not the whole overlay.
6. **Never invent a number.** No known length means no progress fraction and no "left" time.

## 2. Layout

1920x1080. Text y values are **cap-band centres**, as `lamplight::text_vcenter` takes them. Safe area
is x 96-1824, y 36-1032; only the fade and soft shadows leave it.

| Element | Position | Type |
|---|---|---|
| Title | x 96, y 774, max 1100 wide (`fit_title`) | 56 Bold, Cream |
| Facts | x 96, y 828, max 1100 wide | 28 Medium, Sand |
| Ends | Right edge 1824, y 828 | 28 Bold, Cream |
| Clock | 28 left of Ends, y 828 | 28 Medium, Sand |
| **Line** | x 96-1824, centre y 878 | 14 high; 22 when focused or scrubbing |
| Elapsed | x 96, y 914 | 30 Bold, Cream |
| Time left | Right edge 1824, y 914 | 30 Bold digits, Medium "left", Sand |
| Transport glass | x 776, y 908, 368x120, radius 60 | |
| Back 10 | Centre 836, 968; 80 across | Icon 60, number 24 Bold |
| Play/Pause | Centre 960, 968; 96 across | Icon 56; the play triangle is nudged 2 right |
| Forward 30 | Centre 1084, 968; 80 across | Icon 60, number 24 Bold |
| Status | x 96, y 972 | Icon 34, text x 140; 28 Bold Cream, detail 28 Medium Sand |
| Time plate | y 760, 78 high, radius 28, centred on the lamp, held inside 96-1824 | 46 Bold; change 28 Bold Sand |
| Scrub hints | Centred on 960, y 978 | 28; key Bold Cream, meaning Medium Sand |
| Later: track buttons | Right edge 1824, y 936, 72 high, 16 gaps | Icon 36; focused one opens left to show its name, 28 Bold |

**Reading order:** title, where am I, what can I press, everything else. The facts line reads
`2024 · 4K · Dolby Vision · Atmos · 62.1 GB` for a film and `S1 E4 · The Quiet Hour · 4K · HDR10` for
an episode. Leave out what is not known; never show a filename.

**Digits** in Elapsed, Left, the time plate and the tape sit in fixed cells 0.62 em wide, because
National Park's figures are proportional and a running clock would shuffle. Format: `9:07`, `31:20`,
`1:12:40`.

## 3. Tokens

### 3.1 Colour

Cream, Sand, Fire, Ink, Star and T0 are the existing Lamplight values. `RIM` is `(1.0, 0.94, 0.86)`.

| Part | Paint |
|---|---|
| Glass, top | `mix((0.20, 0.12, 0.18), tint * 0.62, 0.42)`, alpha 0.80 |
| Glass, bottom | `mix((0.10, 0.06, 0.11), tint * 0.40, 0.36)`, alpha 0.88 |
| Time plate | The same colours, alpha 0.92 / 0.95 |
| Glass rim | `RIM` 0.14, plus 0.34 on top, 1.6 px |
| Glass shadow | `shadow_outside`, blur 26, down 10, `(0.008, 0.02, 0.035)` at 0.42 |
| Key, resting | `RIM` 0.10 falling to 0.06; Play/Pause 0.17 to 0.11. Icon Cream |
| Key, focused | 8 px larger, `mix(Fire, white, 0.10)` falling to Fire, icon Ink, Fire glow blur 30, down 5, 0.36 |
| Key, pressed | As focused, but 2 px smaller than resting |
| Key, unavailable | `RIM` 0.04 to 0.03, icon Cream 0.34, skipped by the arrows |

The tint is stronger here than in `glass_impl` (0.42 against 0.20) because there is no artwork nearby
to carry the colour. Use `shadow_outside`, not the filled contact shadow `glass_impl` draws: over
video, that fill would show through the pane as a grey slab.

### 3.2 The line, back to front

1. Shadow: blur 14, down 3, 0.40.
2. Track: glass colours at 0.86, rim `RIM` 0.24 at 1.4 px.
3. Buffered: Cream 0.26, from the start to the buffered end.
4. Played: Cream 0.40 at the start rising to 0.94 at the playhead, one `grad4`, with a rounded cap on
   the left (a rounded rect under `Painter::clip`).
5. Playhead:
   - **Bead** (arrows elsewhere): T0 disc 32 at 0.92, Cream disc 22.
   - **Lamp** (arrows here): glow blur 34 at 0.46, T0 disc 50, Fire disc 38, warm white core 14. The
     last 220 px of the played part warm from clear to Fire.

While choosing a new place, a 6x34 Cream notch with a dark edge stays at the real position and the lamp
moves away from it. The stretch between is Fire 0.62 going forward, or `mix(T0, Fire, 0.30)` at 0.86
going back. After OK the lamp dims to 0.35 until the picture arrives.

### 3.3 The fade

Stacked full-width `Painter::rect` gradients in exact black.

| State | Stops (y: alpha) |
|---|---|
| Full overlay, scrubbing | 500: 0, 640: 0.24, 744: 0.60, 880: 0.78, 1080: 0.88 |
| Peek, loading | 740: 0, 840: 0.52, 900: 0.72, 1080: 0.84 |
| Paused, settled | 790: 0, 900: 0.68, 1080: 0.82 |

It must be exact black: that is unaffected by the HDR gain and by alpha conversion (section 9).

## 4. States

| State | What is drawn | Leaves when |
|---|---|---|
| **Hidden** | Nothing. One transparent frame, then no swaps | A key or the pointer |
| **Full** | Everything in section 2 | 4 s without a key, if playing |
| **Peek** | Line, times, time plate | 1.2 s after the jump lands |
| **Scrub** | Line, times, time plate, hints; title and keys fade out | OK, Back, or 8 s without a key (cancels) |
| **Settled** | Thin 6 px line at y 962; icon, `Paused` and title at y 918; times at y 1000; all at 0.90 | Any key returns to Full |
| **Loading** | Line with a sweep, times, `Loading 40%` | 300 ms after buffering ends |

- **Playback starts:** show Full for 3 s from the first picture, focus on Play/Pause. Before that,
  status reads `Starting` and only Back works.
- **Paused:** Full for 6 s, then Settled, so the picture can be looked at. After 2 minutes Settled dims
  to 45% and moves 2 px each minute to protect the OLED.
- **Focus on opening** is always Play/Pause. OK, OK is therefore always "show, pause".
- Every key press restarts the timer. A held key never lets it run out.
- Loading only appears after 400 ms of buffering. If Full or Scrub is open, it stays open and only the
  sweep and status are added.

## 5. Remote

| Key | Hidden | Full, on a key | Full, on the line | Scrub |
|---|---|---|---|---|
| OK | Show | Press it | Pause or play | Jump there |
| Left / Right | Peek: -10 s / +30 s | Move, stop at the ends | Start scrubbing | Move the lamp |
| Up | Show | To the line | Nothing | Nothing |
| Down | Show | Hide | To the last key used | Nothing |
| Back | Stop playback | Hide | Hide | Stay here, back to Full |
| PlayPause | Toggle, show | Toggle | Toggle | Jump there and play |
| Play / Pause | Do exactly that, show | Same | Same | Play jumps; Pause cancels and pauses |
| Rewind / FastForward | As Left / Right | Peek step, stays Full | Start scrubbing | Move the lamp |
| Stop | Stop playback | Same | Same | Same |

From Settled, Back stops playback; other keys behave as Hidden, except OK, which plays at once.

**Steps.** A tap is -10 / +30 s in Peek and on the keys, and 10 s either way when scrubbing. Holding:

| Held for | Step, every 100 ms |
|---|---|
| 420 ms | 10 s |
| 1.5 s | 30 s |
| 3 s | 60 s |

Limit a step to 1/150 of the length, but never below 5 s, so a short episode stays controllable. A
2.5 hour film takes about 17 s to cross.

**When the seek is sent.** Peek: 500 ms after the last press or release, once, with the total. The skip
keys: at once, relying on the session's existing single-flight merging. Scrub: only on OK. The film
keeps playing at the old place until then, so Back costs nothing.

**Pointer.** Moving it shows Full; hovering focuses; click is OK. Hit areas are 104 px circles for the
keys and y 846-900 for the line, where a click jumps directly.

## 6. Motion

`out` is `1 - (1 - t)^3`. Focus colour, icon and text changes happen on the same frame as the key press.

| Motion | Time |
|---|---|
| Show Full | 160 ms `out`: fade in, foreground rises 16 px. The fade layer only fades |
| Hide | 200 ms linear fade, no movement |
| Peek in / out | 100 / 200 ms fade |
| Key focus growth | 120 ms `out` |
| Key pressed | 80 ms down, 120 ms back |
| Line 14 to 22, bead to lamp | 140 ms `out` |
| Lamp and time plate to a new target | 90 ms `out`, retargets from where it is; follows directly when held |
| Full to Scrub | 140 ms cross-fade; the line does not move |
| Full to Settled | 400 ms `out` |
| Waiting for a jump | Lamp breathes 0.35 to 0.60 over 1.2 s |
| Loading sweep | 300 px wide highlight, playhead to end, 1.4 s, 0.4 s rest |
| Tape to line | 240 ms cross-fade |

A key press during Hide reverses it from its current opacity. **Reduce motion:** every movement becomes
a 120 ms fade; the sweep and the breathing hold still.

Draw only when something changed: an animation is running, the displayed second changed, or the state
changed. `play_session` currently swaps on every 10 ms tick while the overlay is visible.

## 7. Unknown length

**The line becomes a tape.** The lamp stays at x 960 and time runs beneath it, 1 px per second, about
14 minutes each way. It shows where you are and how far a jump goes, without claiming how much is left.

- Ticks each minute (3x8), labelled ticks every five (3x16, 26 Bold at y 914). Labels stay clear of the
  transport (hidden at x 730-1190). Both ends fade over 300 px.
- Elapsed sits above the lamp at 38 Bold, y 826. There is no "left" time.
- With a runtime from metadata, the corner reads `Ends about 9:30`. Without one, only the clock.
- The lamp is always lit here because it is the tape's fixed mark. When a transport key has focus, use
  the bead instead, so there is still only one Fire. (The mockup shows the line focused.)
- Scrubbing slides the tape under the lamp; the notch travels with the real position.
- **Forward limit:** metadata runtime less 60 s. Without metadata, 10 minutes per jump, so a guess
  cannot run off the end and finish the film.
- When the real length arrives, cross-fade to the line. If scrubbing, wait until that ends.

This also covers the present build, which has no length at all.

## 8. Edge cases

| Case | Behaviour |
|---|---|
| Jump pending | Notch at the old place, dimmed lamp and plate at the new one. More presses move the target |
| Jump landed | Keep showing the target until the reported time is within 2 s of it, or 3 s pass. Otherwise the playhead flicks back |
| Jump refused | Lamp returns to the notch in 200 ms. `Couldn't jump. Still at 1:12:40` |
| Pause or play refused | Icon returns to the true state. `Couldn't pause` / `Try again` |
| Error text | Star icon, Cream words, never red, never a service message. Stays 4 s; the raw error goes to the log |
| Playback fails | Leave the player and use Detail's failure form. Not an overlay state |
| No position yet | `Starting`; no times, no playhead, skips unavailable |
| Loading percentage | Shown only when the service gives one |
| Buffered range missing | Leave the band out |
| Within 30 s of the end | Forward goes to 5 s before the end, never past it |
| Live or a sliding HLS window | Tape, `Live` in place of Ends. If jumping is refused, skips are unavailable and Up does nothing |
| Long title | Shrinks to 70%, then an ellipsis. It never wraps |
| No artwork colour | Dusk Fire as the tint, which gives warm brown glass |
| 2.39:1 film | The overlay is allowed over the picture; it does not move into the black band |

### HDR and Dolby Vision

`nuvio_ui::output_gain` documents that this TV raises the graphics plane during HDR, so the same cream
looks far brighter. When the playing source is HDR:

- Draw the whole overlay inside `output_gain(0.75, ...)`.
- Let less picture through the fade: `alpha' = 1 - (1 - alpha) * 0.60`, applied to every non-zero stop.

Both numbers are starting points to tune on the TV. The gain alone is not enough: it darkens the text
but not the video behind it, and dropped the worst contrast to 2.3 in an earlier version.

### Contrast

Measured by the script against a **full white** frame, using the lightest 3% behind each string:

| | Lowest, SDR | Lowest, HDR settings |
|---|---|---|
| Full overlay | 5.5 (title) | 5.4 (facts) |
| Peek, loading | 6.7 | 5.7 |
| Paused, settled | 5.0 | 4.6 |

All pass 4.5:1. The HDR column assumes video white equals graphics white; a real highlight can be
brighter, so check a bright HDR scene by eye. Ink on Fire is about 9.6. Focus is also shown by size and
a filled shape, the paused state by icon and word, and nothing relies on tint. Smallest text is 24.

## 9. Building it

**Fix first, or colours will be wrong on the TV.** Neither call exists in the app today:

1. **Alpha conversion.** The compositor multiplies colour by alpha again, so translucent pixels come
   out too dark (`crates/gfx/src/gfx/straighten.rs` explains it). `play_session` swaps without the
   correction. Per overlay frame: `straighten::frame_begin()`, clear, draw,
   `straighten::straighten_surface(true)`, swap.
2. **HDR gain**, as above.

**Data the overlay needs**

| Need | Today |
|---|---|
| Title, facts, runtime, HDR flag | Not passed to `play_session`. Add one `NowPlaying` argument |
| Tint | Already in the `lamplight` thread-local |
| Real position during a jump | `ControlState.position_ms` returns the target. Expose the reported position too |
| Length | Not parsed. Probably in `sourceInfo`; log its numeric fields on the TV to find the name and unit |
| Buffered end, percent | `bufferRange` carries `endTime` and `percent`, but only reaches the log. Unit unconfirmed |
| Loading | `bufferingStart` / `bufferingEnd` are parsed but not exposed |
| Holding a key | `Overlay::on_key` ignores releases and the loop has no repeat. Track pressed and released, as `RemoteRepeat` in `wayland.rs` does |

**Drawing:** everything is `rect`, `rect_rimmed_w`, `shadow_outside`, `grad4`, `clip`, `text` and
`icons::draw_svg`. No blur, no new shader. `play`, `pause`, `audio`, `cc`, `next` and `alert` icons
exist. Two are new; the number is drawn as text in the middle:

```svg
<!-- skip-back.svg -->
<svg viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="1.9" stroke-linecap="round"><path d="M12 4.2A8.6 8.6 0 1 1 4.96 7.87"/><path d="M12.6 .6v7.2L7.2 4.2z" fill="#ffffff" stroke="none"/></svg>
<!-- skip-forward.svg -->
<svg viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="1.9" stroke-linecap="round"><path d="M12 4.2A8.6 8.6 0 1 0 19.04 7.87"/><path d="M11.4 .6v7.2L16.8 4.2z" fill="#ffffff" stroke="none"/></svg>
```

**Order**

1. Alpha conversion, HDR gain, `NowPlaying`, redraw only on change.
2. Full overlay with the tape, three keys, show and hide, Settled. Complete without a length.
3. Peek, scrubbing, holding a key.
4. Length parsing and the line; buffered band; loading.
5. Pointer, then track buttons.

## 10. To prove on the TV

1. Translucent glass and text edges over a white scene, with alpha conversion on.
2. The gain and fade values in HDR10 and in Dolby Vision, in a dark room.
3. Banding in the fade over a flat grey or sky.
4. Whether the picture stays up through pause, play and several quick jumps.
5. Whether 500 ms before a Peek jump feels deliberate or slow. Try 350 before changing the steps.
6. Whether the tint still reads at three metres; if not, raise 0.42 before raising alpha.
