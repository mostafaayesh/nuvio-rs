# Profiling and memory notes

`NUVIO_PROFILE=1` turns on lightweight timing marks (elapsed since `main`, RSS/HWM/threads from
`/proc/self/status`) appended to `nuvio-profile.log` under the cache data root — on the television
`/media/developer/space.nuviors.webos-cache/nuvio-profile.log`. Off by default; when disabled the
only cost is one `OnceLock` environment check.

Measured on the WSL2 release build (host simulator, WSLg, software GL/llvmpipe). Absolute frame
times and RSS are inflated by llvmpipe's shader JIT and software buffers; relative startup changes
and app-owned data structures are what this records. Re-run with `NUVIO_PROFILE=1` on the TV to
measure the Mali path directly.

## Repeatable benchmark and regression comparison

```sh
# WSL/WSLg (a display is required for the desktop simulator)
cargo xtask profile                      # release build, 1 fixed-script run, compare baseline
cargo xtask profile --runs 3 --fresh     # 3 runs, cold cache
cargo xtask profile --update-baseline    # record median metrics in docs/profile-baseline.txt
```

`NUVIO_BENCH=1` feeds a deterministic key script through the real input loop (Home strip moves,
row switch, Detail open/Back, top bar move) and exits after `NUVIO_BENCH_MS` (default 8500 ms).
`NUVIO_PROFILE=1` writes a single `profile summary:` line (plus startup/page marks) to
`nuvio-profile.log` under the cache root; `cargo xtask profile` parses those into:

| Metric | What it shows |
|---|---|
| `first_frame_ms`, `splash_done_ms` | startup phases (from marks) |
| `frames`, `fps` | presented frames over the benchmark |
| `frame_avg_ms`, `frame_p50_ms`, `frame_p95_ms`, `frame_max_ms` | per-frame paint cost distribution |
| `input_count`, `input_avg_ms`, `input_max_ms` | key press -> presenting frame latency |
| `cpu_user_ms`, `cpu_sys_ms`, `cpu_pct` | process CPU from `/proc/self/stat` |
| `rss_kb`, `hwm_kb`, `threads` | current RSS, peak RSS and thread count |

The benchmark cache lives under `<target>/profile-cache`; `--fresh` deletes it first. Absolute
numbers are host/llvmpipe-specific — compare before/after on the same machine (or the same TV
build). Re-run with `NUVIO_PROFILE=1 NUVIO_BENCH=1` on the TV for on-device numbers.

## Startup (clean cache, release, three runs)

| Phase | Before | After |
|---|---|---|
| `init_blur` | 46 ms | removed (never used by the app) |
| `look::init` hero atlas | 36 ms | removed (dead Cabin UI, hero never drawn) |
| `lamplight::init` | 58 ms | 1 ms (valley texture + blue-noise generator removed; only 480x100 dissolve generated) |
| First frame drawn | 169–307 ms | 164–189 ms |
| Home catalog loaded | 442–562 ms | 412–476 ms (network-bound) |
| Splash done | 1511 ms | 1167–1204 ms clean / 768 ms warm |

`lamplight::tick` now drives ticks while the splash release/hold is animating, so the handoff no
longer stalls waiting for a background notify. Remaining splash time is the 590 ms brand release
spec plus first poster decode.

## Memory and work done

- Home only queues/decodes the six visible posters per row; switching rows queues that row.
  Catalog only queues its 14 visible posters; Search initially queues 6 visible results.
- Removed the eager six-backdrop prefetch on every poster queue (backdrops load only after 300 ms
  rest on a title).
- CPU-decoded poster/backdrop pixels are dropped from `ArtStore` immediately after GPU upload
  instead of remaining duplicated for process lifetime.
- GPU texture budget is bounded: 28 posters (~19 MB) and 4 backdrops (~8 MB) LRU; evicted ids are
  re-queueable and visible items are re-requested when missing. Shown/target backdrops are pinned.
- Removed the dead lateral `screen.rs` draw tree (~35 KB source) and `look.rs` entirely; deleted
  the unused `prefetch_images` worker path.
- Fixed `queue_posters` / `detail` art path spawning a fresh worker on every redraw (thread churn
  during detail animations and pointer motion).

| Metric (clean cache, 9 s run) | Before | After |
|---|---|---|
| RSS at 9 s | ~247 MB | ~179 MB |
| Peak RSS (`VmHWM`) | ~227 MB | ~204 MB |
| Plates decoded at boot | 26 | 6 |
| Peak thread count | 23 | 20–22 |

Warm-cache session through Home → Movies → Series → Home → Search → Detail → Settings → Home kept
to at most 28 poster textures (after trim) and 2 backdrop textures; RSS growth on the host after
first warm boot reflects llvmpipe retaining freed GL memory, not app-owned buffers.

## Runtime observations (host, llvmpipe)

- First use of a shader/textured quad pays a one-time llvmpipe compile cost (~100–500 ms); steady
  frames on all pages are 0.5–9 ms (Settings ~6–9 ms, others <2 ms).
- Page navigation adds one transition frame per page (`PAGE_MS` 200 ms), then settles to idle —
  no continuous redraw at rest.
- Search typing already debounces 260 ms; Home catalog is the network long pole.

## Next candidates

- Re-measure the same profile log on the TV (`NUVIO_PROFILE=1`), especially `init_text`
  (font load / fontdue parse), `init_gl` and first-frame draw.
- Reduce `cache::MEM_MAX_BYTES` (24 MB) if TV RSS pressure shows up; disk cache already backs it.
- Cache `stream_addon_base()` configuration per boot instead of file checks (now once per Settings
  draw, not per row).
- Pre-warm Home text during the splash hold (`Painter::recording`) per BRAND-TRANSITIONS §6.
