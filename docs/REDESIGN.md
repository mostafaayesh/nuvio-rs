# Nuvio UI — First Light (v2 revision)

Status: revised after Opus critique (2026-12-25). The first First Light pass was distinctive but
too warm and lacked a second focus cue; v2 fixes the colour system, focus model and motion.

Files:
- `docs/mockups/first-light-home.png` — dark poster (The Odyssey) focused; cold dim sky; ridge, pines, lookout tower
- `docs/mockups/first-light-browse.png` — 8×3 contact sheet, all Night Snow engravings, one full-colour cell, fixed bottom caption strip
- `docs/mockups/first-light-focus.mp4` — 3.67s, 24fps: five quick Left moves (Dune: Part Two → Ray Gunn → The Odyssey → Dune → You Can See Everything → I Play Rocky)
- Earlier identity reference: `nuvio-lm-v6-*.png`, `little-meridian-style.md`, `little-meridian-palettes.json`

## Direction — "First Light": focus develops the picture

All unfocused artwork (posters, backdrops, contact-sheet cells) is engraved in **one cold, dim
palette — Night Snow** — using six tones and blue noise on a visible 2px pixel grid (960×540 art
pixels at 1080p). The focused title is the only thing that develops into full colour, framed by a
4px cream outline and a small Fire tick. Colour and warmth mean focus; there is no per-title
palette and no warm world.

This fixes the v1 failure where 14/23 cells mapped to Ember/Dusk (sepia) and focus could be
darker than an unfocused neighbour.

- **Night Snow plates/cells:** Snow palette tones × 0.66 (T0 `#0D0F1E`, T1 `#1A1C2D`, T2 `#303442`,
  T3 `#515466`, T4 `#7A7C88`, T5 `#9B9CA4`).
- **Night Snow sky:** source backdrop normalised then limited to tones T0–T2 and × 0.62
  (quiet, cold, never bright); sky reads as place texture, not a competing hero image.
- **Engraving:** local contrast boost (unsharp + 2–98% luminance) before `floor(tone*5 + blueNoise)`
  to rescue faint poster titles (Dune: Part Two, Endgame, Spider-Man). Whole art pixels only.
- **Focus cue (two):** full colour + 4px cream outline (5px offset outside the plate) + Fire tick
  (48×4px under the focused plate). Fire appears nowhere else.
- **Flat ground:** true black `#000000` behind all text/title bar; tinted tones only inside pictures.

Banned: per-title palettes, warm sepia world, pills/rounded cards, floating panels, glows,
large sidebars, full-width list bars, stock hero+shelf layout, dither over pixel-scaled type.

## Type & chrome

- Smooth condensed type: Bahnschrift (Bold/SemiBold SemiCondensed, SemiLight SemiCondensed).
  **Licensing risk:** Bahnschrift is a Windows font — do not ship without verifying rights; pick
  an open DIN-style condensed face (e.g. Barlow Condensed / IBM Plex Sans Condensed / DIN-like
  OFL) before the app build. Never pixel fonts.
- Sizes (min 24px): 58px focused title, 30–32px section/cell titles, 26–27px meta, 24px nav.
- Top bar 72px black: `NUVIO` left; right `HOME  MOVIES  SERIES  LIBRARY  SEARCH  SETTINGS`.
  Active range = cream text + 34×3px cream underline. Search and Settings live here (Settings
  holds TorBox sign-in).
- No PLAY/DETAILS labels on Home.

## Home (`first-light-home.png`)

- 72px title bar over a full-width cold dim sky (focused title's backdrop, engraved in Night Snow).
- A wide terrain strip: black ridge silhouette, thin cold lit ridgeline (Snow rim tone), black
  pines clusters at edges and small pines between, and a recognisable lookout tower on the right
  ridge — observation deck with railing, roof overhang, A-frame legs with cross-braces, one pale
  cold window (not Fire).
- Carousel of 13 featured titles; **five plates visible, two on each side of the centred focused
  plate**. Plates are seated on the ridge line: their bottom edge meets the ridge under their
  centre (no floating cards). Neighbour spacing 340px, plate 240×360.
- Centred focused plate = full-colour poster + 4px cream outline + Fire tick below. All other
  plates = Night Snow engravings. Ridge/terrain slides horizontally in whole art pixels (22 art
  px per focus step) with plate movement as parallax; plates slide on whole art pixels too.
- Caption centred under the ridge on flat black: 58px uppercase title, 27px meta
  (`year · genres · runtime · Ends HH:MM`), nothing else.
- Range is larger than the window (13 titles in proof, continuous ranges in app); moving Left/Right
  shifts the strip under the focused plate, clamped at ends so focus always stays centred with two
  neighbours per side.

### Remote model (Home)

- **Left / Right**: move one plate along the strip.
- **OK**: open Detail (PLAY already focused there).
- **Play key**: play focused title immediately.
- **Up**: reach the top bar; **Down**: next range (Movies / Series / Library).
- **Back**: previous range / exit only from root.

## Browse (`first-light-browse.png`)

- 72px title bar, then an **8×3 edge-to-edge contact sheet**: 24 cells 240×306, square corners,
  separated only by 2px black lines (no gaps/rounding). Posters are cropped to fill 240×306.
- Every cell is a Night Snow engraving; the focused cell is full colour with a 4px cream outline
  inset inside its perimeter.
- **Fixed bottom caption strip** (90px flat black, y=990..1080) — never covers artwork:
  - Fire 4×46px bar; 32px uppercase title; 26px meta (`year · genres · runtime`).
  - Right side: `SORT: POPULAR   GENRE: ALL` in muted cream (filters live here/top bar, no pills).
- Continuous loading beyond 24 titles; focus moves cell-to-cell with D-pad; no dead zones.

## Detail (direction)

- Opens with the backdrop and plate developed full colour; large condensed title, metadata,
  cast/director, synopsis on a flat foreground cut by the ridge; `PLAY` (auto-selects best parsed
  source) and `LIBRARY`.
- Sources as a plain vertical list with parsed facts (`4K · Dolby Vision · 18.4 GB`), best marked
  typographically (no badges/panels); series get season tabs + episode shelf with thumbnails.
- Tolerant per-entry stream parsing: one malformed Comet entry must not fail the list.

## Search (direction)

- One-line alphabet strip along the bottom, condensed query readout; results are Night Snow
  plates that dissolve as you type, focused plate develops full colour + cream outline. No submit
  step, no stock keyboard panel.

## Motion (`first-light-focus.mp4`)

- 24fps, 3.67s, 1920×1080; five quick Left moves at 0.28s intervals from Dune: Part Two (idx 7)
  through Ray Gunn, The Odyssey, Dune, You Can See Everything to I Play Rocky (idx 2).
- **Immediate feedback**: caption, cream outline, and Fire tick switch/move with the keypress;
  strip slides over 160ms (eased), plate develops/reverts through blue noise in 220ms/120ms.
- **Sky discipline**: sky never changes while focus is moving. Only after focus rests 300ms does
  the old sky fade to black (200ms), then the new sky fade in from black (300ms) — never face over
  face, never blue-noise dissolve between two busy images.
- Captions never overlap; no blacked-out lower third during moves (caption switches instantly).
- Grain stays fixed to each picture; no scaling of dithered/engraved art; terrain shift is whole
  art pixels (2px display steps at 1080p).
- H.264 preview compresses grain; the app must render exact art-grid pixels, not video frames.

## Critique items addressed

| Critique | Fix in v2 |
|---|---|
| 14/23 Ember/Dusk sepia world; Fire has no cold ground | Single cold dim Night Snow palette for all unfocused art; full colour + Fire only for focus |
| Focus could be darker than unfocused neighbour | Dimmed six-tone plates (×0.66) vs full-colour focused plate + cream outline + Fire tick |
| Colour alone fails on B&W posters | 4px cream outline around focused plate/cell; Fire tick under Home plate |
| DETAILS unreachable / PLAY & DETAILS both looked focused | Removed Home action labels; remote model: OK = Detail, Play key = play; only Fire cue is the focused plate tick |
| Search/Settings missing from top bar | Top bar now HOME MOVIES SERIES LIBRARY SEARCH SETTINGS |
| Focus moved off-centre | Focus always centred; strip slides under it with two neighbours per side; ridge slides in whole art pixels |
| Sky too bright/competes; face-over-face dissolve | Sky limited to T0–T2 dim Night Snow, delayed 300ms, fades through black |
| Slow feedback / lagging Fire tick | Caption/outline/tick immediate; slide 160ms; develop 220ms; sky only after rest |
| Browse caption covered poster | Fixed 90px bottom caption strip; 2px black cell lines; filters shown in strip |
| Engraved weak titles invisible | Local contrast boost before engraving; dark poster (The Odyssey) focused on both proofs |
| Terrain mostly hidden, plates float, tower reads as hut | Plates seated on ridge; tower redrawn larger with deck, railing, roof, A-frame legs/braces, window; pines + lit ridges visible |
| Bahnschrift license | Flagged: verify or replace with open DIN-style condensed face before app build |

## Remaining proof tests (TV, not yet done)

1. Sofa-distance recognition of engraved posters (Night Snow dim at ~10ft), especially dark
   posters (Proxies, Clayface, Die Hard).
2. Grain survival through TV scaling/sharpening; develop/slide smoothness at 60fps on Mali-G57.
3. Real remote mapping (OK = Detail, Play key = play, Up/Down/Back) on the device.
4. Opacity/contrast measurements on the actual OLED.

## Build order

1. Navigation core: stable focus ids, real back stack, per-page focus memory, range/top-bar model.
2. Artwork pipeline: Night Snow plate/cell engraving + full-colour target, 64×64 blue-noise tile,
   2px art-grid buffers, sky T0–T2 quiet variant; pre-bake per-title layers.
3. Home: centred 13-title carousel, terrain/ridge parallax, immediate outline/tick/caption,
   delayed sky-through-black.
4. Browse contact sheet + fixed caption strip + Detail spread (auto source, tolerant parse) + Search.
5. Library/Settings in the same field-guide material language; retire old `look.rs`/`screen.rs`.

## Implemented thin slice (host-verified 2026-12-25)

- `app/src/firstlight.rs`: real artwork pipeline � Cinemeta popular movies (13 titles), poster/background
  URLs upgraded to `/large/`, fetched over `nuvio_net` on worker threads, decoded through the bounded
  pure-Rust decoder (`image` gained the `webp` feature in `crates/gfx` because MetaHub serves WebP),
  resized, Night Snow engraved with a 64x64 blue-noise tile (Night Snow plates x0.66, sky limited to T0�T2
  and x0.62), plus 3x3 unsharp local contrast before engraving.
- Home is now the First Light strip: 13-title centred carousel, 5 plates visible, pinned 4px cream focus
  frame and Fire tick at constant centre height, flat caption (title + year/genres), 72px top bar with
  HOME/MOVIES/SERIES/LIBRARY/SEARCH/SETTINGS (active underline), cold lit ridgeline, no tower/pines yet.
- Full-resolution develop: focused plate transitions from the 120x180 engraving to the clean 240x360
  poster through the blue-noise threshold (220ms), old plate reverts in 120ms; strip slides 160ms.
- Delayed sky: waits 300ms after focus rests, fades through black (200ms out, 300ms in) to the focused
  title's quiet engraving; cancels when focus moves again. Backgrounds are fetched lazily per focused title.
- Home input: Left/Right moves the strip, OK opens the existing Detail (and Back returns Home from a
  Home-opened Detail); Up/Down/top-bar focus not implemented yet. Font is still bundled Inter; the open
  condensed display face is still to be chosen.
- Host proof: `docs/mockups/firstlight-slice-host.png`; clippy/fmt and 12 app tests green.
  TV proof (near-black sky crush, grain/shimmer, sofa recognition, hold-key 60fps) still pending.

### Live-critique fixes (2026-12-25)

- Develop texture alpha was 0: compose_develop now writes alpha 255, so plates actually develop over the engraving.
- Final animation frame is always drawn (was_animating edge in State::tick); plates no longer freeze half-developed until an unrelated repaint.
- Sky fade no longer flashes when interrupted: a new focus press keeps the current sky alpha and ramps back to the settled sky over 150ms instead of snapping to full brightness.
- Caption now carries runtime and local `Ends HH:MM` (MetaPreview gained `runtime`; app uses libc localtime_r). Bottom label shows range + next range hint.
- Sky average brightness is capped per title (target luma 31) so bright backdrops like I Play Rocky match the quiet sky set.
- Terrain ridge raised and given real relief, slides with the strip in whole art pixels (parallax), and Night Snow plate dim raised to 0.70 for dark-poster legibility.
