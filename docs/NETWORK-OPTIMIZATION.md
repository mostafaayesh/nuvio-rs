# Network optimization: research and changes

Measured 2026-12-31 against the live endpoints (Cinemeta v3.0.14, Metahub). Goal: fewer
bytes and fewer requests without reducing visible quality.

## Findings

### Compression (biggest single win)
- Cinemeta answers uncompressed JSON by default; with `Accept-Encoding: gzip` the popular
  catalog drops **127,244 B → 23,466 B** (82% smaller); `br` gives 23,361 B. Series meta
  (Breaking Bad, 67 videos): 39,269 B → 7,905 B.
- `nuvio_net` never set `CURLOPT_ACCEPT_ENCODING`; every JSON fetch was raw. The net layer
  now asks libcurl for gzip/br/deflate and decompresses transparently (no code changes needed
  in the data layer).

### Artwork sizes (Metahub)
| Asset | Size | Bytes | Resolution |
|---|---|---|---|
| poster | small | 26,932 | 300×450 WEBP |
| poster | medium | 72,829 | 500×750 JPEG |
| poster | large | 205,298 | 780×1170 JPEG |
| background | small | 26,425 | 480×270 JPEG |
| background | medium | 782,828 | 1920×1080 JPEG |
| background | large | 782,828 | 1920×1080 JPEG |
| logo | small/medium/large | 65,517 each | same PNG |

The app draws posters at 216×324; it was rewriting every URL to `poster/large` (205 KB).
It now requests `poster/small` (300×450 WEBP, 27 KB — still larger than the draw box, so
downscales cleanly). Backdrops stay `background/medium` (the 1920×1080 source is downscaled
to the 1280×720 upload size); `large` is byte-identical so the rewrite was removed.

### Episode stills (Metahub episodes)
| Size | Bytes | Resolution |
|---|---|---|
| w300 | 15,963 | 300×169 |
| w500 | 36,451 | 500×281 |
| w780 | 75,929 | 780×439 |
| original | 375,610 | full |

Cinemeta's series meta returns `episodes.metahub.space/.../w780.jpg` URLs; the 324×182
rail tiles now request `w500` (about half the bytes, still larger than the draw box).

### Unused fields in catalog payloads (cannot be projected server-side)
Field weight across the 49-item popular catalog (raw JSON, before gzip):

| Field | Bytes | Used by app |
|---|---:|---|
| `links`, `affiliates` | 61,773 | no |
| `description` | 8,232 | yes |
| `trailerStreams`, `trailers` | 11,806 | no |
| `popularities`, `popularity` | 4,710 | no |
| `cast`, `writer`, `director` | 5,207 | director yes, rest no |
| `behaviorHints`, `slug`, `dvdRelease`, `awards`, `country`, `genre` (dup of `genres`) | ~8,400 | no |
| fields we actually use | 22,181 | yes |

Cinemeta has no field-selection parameter, so parsing already discards these fields; with
gzip the whole payload is cheap. `MetaPreview` only stores the fields the UI needs.

### Endpoints and request shaping
Cinemeta catalogs (from its manifest): `top` (Popular), `year` (New), `imdbRating` (Featured),
plus `last-videos` with `lastVideosIds=<tt-id>` and `calendar-videos`.
- “Highly rated” previously fetched **4 pages of `top`** (≈500 KB raw). It now reads 2 pages
  of the dedicated `imdbRating` catalog and filters by rating/age.
- `last-videos/lastVideosIds=<ids>` returns `metasDetailed` for specific series (Breaking Bad:
  11.9 KB raw / ~2 KB gzip) instead of full `/meta/series/<id>` (39 KB raw) — candidate for
  the future new-episode shelf.
- No batch `/meta` endpoint exists (multi-id and query variants return 403/404); per-title
  meta is the only option.

### Eager meta prefetch removed
Home, catalog, search and detail used to call `prefetch_meta_batch` for 6–10 titles after
each load. For series that pulls full metas with every episode (Breaking Bad 39 KB raw), for
titles the user may never open. All four eager calls and the prefetch helper are removed;
Detail already fetches the meta it needs when opened and caches it for 6 hours.

## Instrumentation
`app/src/cache.rs` now counts real network fetches, response bytes, duplicates (same URL
fetched from the network more than once), cache hits (memory/disk), stale fallbacks, and a
per-category split (meta/catalog/stream/art/other). Counters are printed on the existing
`profile summary:` line as `net_requests`, `net_bytes`, `net_duplicates`, `net_cache_hits`,
`net_stale_hits`, `net_meta_requests`, `net_catalog_requests`, `net_stream_requests`,
`net_art_requests`, `net_other_requests`, so `cargo xtask profile` and the simulator benchmark
track traffic per run. `NUVIO_PROFILE=1` shows them at exit.

## Applied follow-ups
- Backdrop fetch now waits for a 650 ms focus rest (was 300 ms), so skimming a shelf does not start 783 KB downloads.
- Episode stills use Metahub w500 (36 KB) instead of w780 (76 KB).

## Remaining candidates
- Backdrop fetch debounce: currently a 300 ms focus rest starts a 783 KB download; raise or
  gate on stable focus to cut traffic when skimming a shelf.
- Use `last-videos` per followed series instead of full meta for new-episode detection.
- Periodic cache TTL review (catalog 15 min, meta 6 h, streams 3 min, art 7 d).
- Optional low-data mode: `background/small` (26 KB) when the user accepts softer backdrops.
