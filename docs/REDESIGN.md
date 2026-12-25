# Nuvio UI — First Light redesign

Status: mockups + motion proof ready for review (2026-12-25). The earlier template-like
artwork-hero direction was rejected as generic and replaced by **First Light**.

Files:
- `docs/mockups/first-light-home.png` — engraved sky, five plates on a ridge, one full-colour plate
- `docs/mockups/first-light-browse.png` — edge-to-edge 8×3 contact sheet, one plate in colour
- `docs/mockups/first-light-focus.mp4` — 4.7s focus move Dune: Part Two → Ray Gunn → The Odyssey
- Earlier identity reference: `docs/mockups/nuvio-lm-v6-*.png`, `little-meridian-style.md`,
  `little-meridian-palettes.json`

## Direction — "First Light": focus develops the picture

Every poster and backdrop is engraved in six inks with blue noise, on a visible 2px pixel
grid (960×540 art pixels at 1080p). **One focused title develops into full colour** through
the same blue-noise threshold. Colour is focus. Fire (`#FF9E3D`) stays the single accent and
only marks the focused action/tick.

This keeps the original identity (a place — ridges, pines, lookout tower, low sun; print
logic — six inks, blue-noise grain, lit ridgelines; condensed sign-like titles; one warm
light in a cold world) and makes it the interaction model rather than decoration. Real
Cinemeta posters/backdrops do the artwork; nothing is a stock streaming layout.

Banned in this system: pills, rounded cards, floating panels, glossy rims, large sidebars,
full-width bars, generic full-bleed gradient hero + poster shelf, badge clutter, raw torrent
names/hashes, dither over pixel-scaled type.

## Visual system

| Token | Rule |
|---|---|
| Art grid | 2px per art pixel at 1080p (4px at 4K); all pictures enlarged by whole pixels only |
| Engraving | Per-title palette selected from artwork hue against the guide's six ready palettes (snow/dusk/ember/storm/moss/ice); brightness normalised 2–98% → `floor(tone*5 + blueNoise)`; 6 tones only |
| Dither | Blue-noise tile (64×64, seed 7); never blur/resize engraved pictures except whole-number scale; grain belongs to the picture, fixed to it |
| Focus | Focused plate/sky develops from engraved → full colour via the blue-noise threshold; no scale-up on focus |
| Canvas | True black `#000000` for flat ground/title bar; tinted inks only inside pictures |
| Text | Warm cream `#F4EBDD`, secondary `#CBBDAE`, muted `#8B7F73`; flat black ground behind all type |
| Type | Bahnschrift (Bold/SemiBold SemiCondensed, SemiLight SemiCondensed); smooth condensed, never pixel fonts; min 24px, titles 58–72px, meta 27px, actions 28px |
| Accent | Fire `#FF9E3D` on the focused action (`PLAY`) and a 48×4px tick under the focused plate; never decoration |
| Geometry | Square corners for artwork/plates/cells; no gaps in the contact sheet; no panels |
| Safe area | ~72px sides, 72px title bar, caption block below the ridge |

## Home (`first-light-home.png`)

- No hero + shelf template. A 72px black title bar (`NUVIO` + ranges HOME / MOVIES / SERIES / LIBRARY).
- Focused title's backdrop, engraved in its palette, is the full sky.
- Five plates stand along a black ridge/terrain: pines silhouette the edges, a lookout tower
  with one lit window sits on the right ridge, 1-art-pixel lit ridge line uses the focused
  palette's rim tone.
- Four unfocused plates are engraved; the centred focused plate is full colour. A 48×4px Fire
  tick sits under it.
- Caption below on flat black, centred: 58px uppercase title, 27px meta line
  (`year · genres · runtime · Ends HH:MM`), actions `▶ PLAY` (Fire) and `DETAILS` (caption).
- Interaction: Left/Right moves along the ridge; Up/Down moves to another range
  (Movies / Series / Library); OK plays; Details opens the title spread. Focus change
  develops the new plate, dissolves the sky engraved→engraved via blue noise, reverses the
  old plate to engraving, fades old caption out then new caption in.

## Browse (`first-light-browse.png`)

- Edge-to-edge contact sheet under the 72px title bar:
  **8 columns × 3 rows = 24 plates**, 240×336 cells (art grid 120×168), square corners, **no gaps**.
- Every plate is engraved in its own palette; only the focused cell is full colour.
- Focused cell carries a flat-black caption band inside its bottom edge: Fire 4×~60px bar,
  28px uppercase title, 24px `year · runtime`. The band replaces the artwork at the bottom
  of that cell; no floating overlay.
- Left/Right/Up/Down moves cell-to-cell; continuous loading beyond 24; filters live in the
  title bar (range/genre/sort) rather than pill row.

## Detail (direction)

- Whole backdrop plate develops full colour on open; layout resembles a field-guide plate:
  large condensed title, metadata, cast/director, synopsis on a flat foreground cut by the
  ridge; `PLAY` (auto-selects best parsed source), `LIBRARY`.
- Sources shown as a plain vertical list along the ridge with parsed facts
  (`4K · Dolby Vision · 18.4 GB`); best source marked by typography, not badges. Series
  variant uses season tabs and an episode shelf of engraved/focused thumbnails.
- Tolerant per-entry stream parsing: one malformed Comet stream must not fail the list.

## Search (direction)

- One-line alphabet strip along the bottom (a–z + space/delete), query readout in condensed
  type; results are plates that dissolve as you type, focused plate develops full colour.
- No submit step, no stock keyboard panel.

## Motion proof (`first-light-focus.mp4`)

- 24fps, 4.8s, 1920×1080: Dune: Part Two (centre) → Ray Gunn → The Odyssey.
- Plates develop/reverse through blue noise; sky dissolves engraved→engraved through blue
  noise; captions fade out then in (never overlap); tick follows the target.
- Never scale dithered images during transitions; grain stays fixed to each picture.
- Note: H.264 preview slightly compresses grain; the TV/UI must render at exact 2px art-grid
  pixels, not a compressed video frame.

## Proof checks still to run on the TV

1. Sofa-distance recognition: can 10 of 12 engraved posters be named without captions?
   (Mockups suggest yes for most; weak monochrome cases may need bigger plates or more tones.)
2. Silhouette test: hide the wordmark — does it still look like nothing else?
3. On-device grain survives upscaling/sharpening; focus dissolve smooth at 60fps; no shimmer.
4. If recognisability fails: larger plates or more tones; do not switch back to generic
   full-bleed hero.

## Build order

1. Navigation core (reused from prior plan): stable focus identities, real back stack,
   per-page focus memory, rail/range change via Up/Down.
2. Artwork/palette pipeline: hue→palette mapping, luminance normalisation, 64×64 blue-noise
   tile, 2px art-grid buffers; pre-baked per-title engraved and full-colour plates/backdrops.
3. Home ridge screen + focus develop/dissolve motion.
4. Browse contact sheet + Detail spread (auto-source + tolerant parse) + Search strip.
5. Library + Settings as the same field-guide material language; retire `look.rs` cards/sidebar.
