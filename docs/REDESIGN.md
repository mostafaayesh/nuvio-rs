# Nuvio UI — ground-up redesign

Status: approved direction (post-critique), fresh mockups against real Cinemeta artwork.
Mockups: `docs/mockups/redesign-{home,browse,detail,search}.png`.

The previous Little Meridian implementation is retired as a layout target. Keep the crate
foundation (`nuvio_data`, `nuvio_gfx`, `nuvio_ui`, `nuvio_machine`) and replace the app-layer
presentation (`app/src/look.rs`, `app/src/screen.rs`, the `torbox_ui` navigation glue).

## Direction — "one warm light in a dark room"

Artwork carries the colour. The interface stays nearly invisible: true-black OLED canvas,
warm cream type, flat UI. Fire (`#FF9E3D`) means **focus only** — never decoration, never
errors, never active-nav tint. Pixel art / blue noise is reserved for splash, empty states
and missing artwork; never dithered over real posters or backdrops.

## Why (critique findings to fix in the rebuild)

- Focus was a list index, not an identity; rows changing moved focus to random controls.
- `back()` had no history (Detail always returned to Movies/Series); no focus memory per page.
- Search keyboard had a dead zone; Home Up Next was inert; Play and Details did the same thing.
- TorBox library was buried under Settings; catalogs stopped at 8 titles; series only resolved
  episode 1; source rows were identical truncated filenames and overflowed the screen.
- Stream resolver failed whole requests with "invalid JSON" on some titles — needs tolerant
  per-entry parsing so one malformed stream cannot kill the list.
- Unfocused Play was near-black on near-black; dims jumped from 64px titles to 13–18px metadata.
- Real artwork already exists in Cinemeta metadata (`poster`, `background`, `logo`, `cast`,
  episode `thumbnail`) and in `crates/ui` primitives; the old app drew none of it.

## Navigation model

- **96px icon rail**, collapsed by default: Search, Home, Movies, Series, Library, Settings.
  Focused rail expands over content as an overlay (~280px) with labels.
- Only **Left from the first column** enters the rail; **Right** returns to the exact item left.
- Stable focus identities (title id / action id / key id), not indices.
- Real **back stack** with per-page focus memory (returning from Detail restores the poster).
- No on-screen Back rows. Back does not exit the app (except root Back → Home).
- No inert controls: Home focus is Play / Details / shelf posters; Up Next is removed until
  watch-progress exists.

## Screens

### Home (`redesign-home.png`)
- Full-bleed backdrop for the featured title, faded to black at the bottom; no card frame.
- Left-aligned: tiny eyebrow, 72px title, 28px metadata line, 2-line synopsis, Play (Fire pill)
  + Details (outline pill). Title/backdrop update after focus rests ~300 ms.
- Artwork shelves below the hero fold: `Popular now` poster row, then Popular Series / Library
  shelves. Posters are plain artwork with rounded corners; focused poster gets the Fire ring.

### Browse / Movies / Series (`redesign-browse.png`)
- 72px section title; filter pills right-aligned (`Sort: Popular`, `Genre`, `Year`).
- 6-column poster grid, continuous loading (never stops at 8 titles), 2 rows visible at 1080p.
- Focused poster: 1.06× scale, 4px Fire outline with dark gap, title (28px) + year/genre
  (24px muted) revealed underneath. Unfocused posters are artwork only.

### Detail (`redesign-detail.png`)
- Full-bleed backdrop with left-side darkening; title, metadata, synopsis, director/cast.
- **Play** resolves the best source automatically; **My Library** secondary action.
- **Sources panel** on the right: parsed, human-readable facts (`4K · Dolby Vision · 18.4 GB`,
  `TorBox · HEVC · Atmos`), best marked with a subtle `BEST` outline pill. No raw filenames.
- Series variant: season tabs + episode shelf with thumbnails; Play starts next episode.

### Search (`redesign-search.png`)
- Compact 6×5 on-screen keyboard on the left under a rounded query field (A–Z, Space, Delete,
  Clear, Hide). No submit step — results update live.
- Live poster results grid on the right (5 columns) with the same focus treatment as Browse.
- Hardware-keyboard letters also work on hosts.

## Visual system

| Token | Value |
|---|---|
| Canvas | `#000000` (OLED) |
| Ink | `#F4EBDD` warm cream |
| Ink 2 | `#CBBDAE` |
| Muted | `#8B7F73` |
| Fire | `#FF9E3D` (focus only) |
| Surface | `#12100F` / overlay `rgba(10,9,8,0.90)` |
| Hairline | `rgba(255,245,230,0.11)`; strong `0.21` |
| Safe area | 96px sides, 54px top/bottom |
| Type | 72 bold display / 40 section / 28 primary / 24 secondary; nothing smaller |
| Body copy | 26 regular |
| Poster focus | 1.06× scale, 4px Fire outline, dark gap, title revealed |
| Button focus | flat Fire fill with near-black label |
| Buttons (idle) | outline pill on near-black fill |
| Radii | pills for buttons; 10px posters; 16px source rows; 24px panels |
| Errors | plain words + icon + next step; not Fire red |
| Motion | short ease-out (~180–220ms); backdrop crossfade ~300ms |

Anti-patterns banned in the rebuild: boxes around unselected rows, glossy sheens, smooth
gradient chrome on controls, dither over real artwork, emoji in labels, raw torrent names
or hashes in UI.

## Artwork pipeline (Phase 2)

- Metadata source: Cinemeta `poster`, `background`, `logo`, `cast`, episode thumbnails
  (metahub URLs support `large` variants).
- Download over `nuvio_net` on background workers; decode/resize once; cache bounded on disk
  (runtime dir) + small in-memory LRU of GPU textures.
- Missing/failed images: flat tone tile with pixel-art fallback, never a blank hole.
- Profile decoded texture memory and upload cost on the TV (Mali-G57, armv7).
- Backdrop update debounce (~300ms) and cancellation when focus moves quickly.

## Build order

1. **Navigation core** — stable focus ids, back stack, per-page focus memory, rail behavior;
   replace index arithmetic in `screen.rs` and hard-coded `back()` in `torbox_ui.rs`.
2. **Artwork pipeline** — fetch/cache/decode/upload posters, backdrops, logos + fallback.
3. **Home + Detail** — hero, shelves, sources panel, auto source choice, tolerant stream parse.
4. **Browse + Search** — poster grid with filters + live search keyboard.
5. **Library + Settings** — promote Library to the rail; two-pane Settings with TorBox QR sign-in.
6. Retire old `look.rs` cards/sidebar and old mockups as screens land.
