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
cargo xtask profile --runs 3 --fresh     # 3 runs, app cache cleared BEFORE EVERY run
cargo xtask profile --update-baseline    # record median metrics in docs/profile-baseline.txt
```

`NUVIO_BENCH=1` feeds a deterministic key script through the real input loop (Home strip moves,
row switch, Detail open/Back, top bar move) and exits after `NUVIO_BENCH_MS` (default 8500 ms).
Marks are buffered in memory; `NUVIO_PROFILE=1` writes them with a single `profile summary:` line
to `nuvio-profile.log` at exit (sampled before window/GL teardown). `cargo xtask profile` parses
those into:

| Metric | What it shows |
|---|---|
| `first_frame_ms`, `splash_done_ms` | startup phases (from marks) |
| `frames` | presented frames over the benchmark |
| `paint_cpu_avg_ms`, `paint_cpu_p50_ms`, `paint_cpu_p95_ms`, `paint_cpu_max_ms` | CPU time inside `paint_frame` (submission, not GPU/present) |
| `input_count`, `input_avg_ms`, `input_max_ms` | frame paint time on frames that carried a key press (synthetic keys are stamped with the delivery tick) |
| `cpu_user_ms`, `cpu_sys_ms`, `cpu_pct` | process CPU from `/proc/self/stat` |
| `rss_kb`, `hwm_kb`, `threads` | current RSS (before teardown), peak RSS and thread count |
| `art_uploads`, `art_upload_bytes` | artwork uploads made through `nuvio_render` (count and source bytes uploaded) |
| `live_textures`, `live_texture_bytes` | textures currently allocated per `nuvio_gfx`'s ledger (all RGBA/RGB/alpha uploads, at their real bytes per texel) |

The benchmark cache lives under `<target>/profile-cache`; `--fresh` removes it before each run.
Median over even run counts averages the middle two samples. The old baseline was removed with
the Phase 1 harness fixes (docs/QUALITY-COST-PLAN.md); re-record it with the scene benchmark in
Phase 2. Absolute numbers are host/llvmpipe-specific — compare before/after on the same machine
(or the same TV build). Re-run with `NUVIO_PROFILE=1 NUVIO_BENCH=1` on the TV for on-device numbers.

## Startup (clean cache, release, three runs)

| Phase | Before | After |
|---|---|---|
| `init_blur` | 46 ms | removed (never used by the app) |
| `look::init` hero atlas | 36 ms | removed (dead Cabin UI, hero never drawn) |
| `lamplight::init` | 58 ms | 1 ms (valley texture + blue-noise generator removed; only 480x100 dissolve generated) |
| First frame drawn | 169–307 ms | 164–189 ms |
| Home catalog loaded | 442–562 ms | 412–476 ms (network-bound) |
| Splash done | 1511 ms | 1167–1204 ms clean / 768 ms warm |

`lamplight::tick` drives ticks while the splash is animating. The launch splash now follows
`docs/SPLASH-REDESIGN.md` (680 ms landing, 1300 ms rest, 460 ms exit); the timing marks will be
re-read after the Phase 2 scene benchmark lands.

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

- Run the Phase 2 scene benchmark in `docs/QUALITY-COST-PLAN.md` (fixtures, state-driven keys,
  per-scene lines, counters) and record the first TV baseline.
- Re-measure the profile log on the TV (`NUVIO_PROFILE=1`), especially `init_text`
  (font load / fontdue parse), `init_gl` and first-frame draw.
- Reduce `cache::MEM_MAX_BYTES` (24 MB) if TV RSS pressure shows up; disk cache already backs it.
- Cache `stream_addon_base()` configuration per boot instead of file checks (now once per Settings
  draw, not per row).
- Pre-warm Home text during the splash hold (`Painter::recording`) per BRAND-TRANSITIONS §6.
