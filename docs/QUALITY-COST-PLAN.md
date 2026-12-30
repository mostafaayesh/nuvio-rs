# Quality and cost plan

Status: **Phase 1 implemented** (harness defects 1-5 and 9, wayland-feature tests in `xtask check`,
`legacy_fn_lines` ratchet in `docs/quality-legacy-lines.txt`, `cargo deny` licences/bans/sources
in CI, stale `docs/profile-baseline.txt` removed, staged `elf_stripped_bytes`/`assets_bytes`
reported; unit-test median averages even samples). Phase 2 is next.

Purpose: companion to `docs/QUALITY-BASELINE.md` (what is gated today) and
`docs/PROFILING.md` (the current benchmark harness). Opus proposed the benchmark, metric and target
tables; the harness defects and tool decisions below come from that review plus a code audit.

Principle: **CI gates deterministic counts and sizes. Host timings are report-only prompts to
investigate. Only a TV run supports a claim that the app is faster, smoother or lighter.**

## 1. Harness defects to fix first

The current numbers do not all measure what their names say. Fix these before adding targets:

| # | Defect | Fix |
|---|---|---|
| 1 | `bench.rs` stamps synthetic keys at `ms - 16`, so `input_avg/max` are always 16 ms | Stamp with the current tick; real TV keys already use the current tick |
| 2 | `frame_*` times `paint_frame` before swap (CPU submission only) | Rename to `paint_cpu_*`; measure `swap_ms` separately |
| 3 | `fps` divides frames by wall time in a damage-driven app | Drop operational `fps`; count presented/idle frames per scene |
| 4 | `profile::finalize` runs after window/GL teardown (`threads=1`) | Take the final `/proc` sample before teardown |
| 5 | `--fresh` clears cache once for all runs | Clear before every run in a cold suite |
| 6 | Profile cache also holds settings/history/library; catalog is live | Fixed fixture settings + local catalog/artwork fixtures; separate live runs |
| 7 | Fixed-time key script can hit the splash/loading page | Wait for state (`splash done`, `page ready`, `settled`), then offset keys; fail on timeout/wrong page |
| 8 | Stored splash baseline (967 ms delta) predates the new 1140 ms minimum animation | Delete the old baseline; re-record after fixes |
| 9 | `quality --update-baseline` locally writes `ipk_bytes=0`, disabling the IPK ratchet | Never let a zero baseline or zero current IPK pass the check; update IPK key from CI artifact only |
| 10 | `controls.rs` tests are `wayland`-only and CI runs only `cargo test --workspace` | Add the wayland-feature test run to `xtask check` once it links on the host runner |
| 11 | `#[expect]` stays satisfied as a legacy function grows | Record per-function lines; gate that no legacy function grows >25 lines |
| 12 | `gfx` GPU timer has no caller for enable/`frame_end` | Wire it in a profiling build on the TV; report "unsupported" if the extension is missing |
| 13 | `play_session` never records frames | Instrument the overlay scene; hidden playback measured by process CPU/memory |

Sampling note: `profile::mark` currently writes the log file inline (including on texture-upload
frames). Buffer marks and samples in memory and write once at exit.

## 2. Tool decisions

Available in this WSL today: `cargo clippy`, `cargo fmt`, `cargo geiger`, `rust-code-analysis-cli`.
`cargo nextest`, `cargo machete`, `cargo deny`, `cargo audit`, `cargo llvm-cov`, `cargo mutants`,
`cargo bloat`, `cargo llvm-lines`, `tokei` are missing locally. `deny.toml` already exists.

| Tool | Decision | Use |
|---|---|---|
| `xtask check` (fmt, clippy host+wayland, tests) | **Keep, extend** | Add wayland-feature tests; no new cost |
| `xtask quality --check` | **Keep, extend** | Ratchets below; fix zero-IPK hole; add `legacy_fn_lines` |
| `xtask profile` | **Rework** | Virtual-clock counter mode for CI; real-clock scene timing for host/TV |
| `cargo deny check licenses bans sources` | **Wire into CI** | Config exists; cheap, deterministic |
| `cargo deny check advisories` | Weekly, non-blocking | Results change without code changes |
| `cargo audit` | **Drop** | Overlaps advisories |
| `cargo machete` | Weekly report | False positives possible |
| `cargo llvm-cov` | Local only | Logic modules; no percentage gate |
| `cargo mutants` | Local only | `motion.rs`, `skip.rs`, metric parsing |
| `rust-code-analysis-cli` | Local, per milestone | Complexity/SLOC hotspot table |
| `cargo bloat` / `cargo llvm-lines` | Local, on size-flag growth | Binary size forensics |
| `cargo nextest` | Optional local | Adopt in CI only if test wall time becomes a problem |
| `cargo geiger` | **Drop from plan** | Token ratchet + vendored unsafe count is enough |
| `cargo hack` | **Drop** | Two real feature sets checked explicitly |
| Criterion microbenchmarks | **Defer** | Until a TV profile names a CPU hotspot |

## 3. Metrics and targets

### 3.1 Hard CI gates (deterministic only)

| Gate | Threshold |
|---|---|
| `owned_unsafe` | no increase (baseline 22) |
| `legacy_complexity_attrs` | no increase (baseline 31, `#[expect]` only) |
| `lock_packages` | no increase (baseline 200) |
| `ipk_bytes` | baseline + 64 KiB; fail if IPK or baseline missing/zero |
| `legacy_fn_lines` | no recorded legacy function grows >25 lines |
| Wayland tests | all pass (`cargo test -p nuvio-app --no-default-features --features wayland`) |
| `cargo deny check licenses bans sources` | pass |
| `idle_frames` | 0 over 10 virtual seconds after settling |
| Settling | animation stops within 2 s of last input |
| `tex_live_bytes` | <= 40 MB (posters 19.4 + backdrops 14.7 + stills 3.5 + slack; logos/splash excluded) |
| `tex_uploads` per animating frame | <= 2 (existing budget) |
| `threads_spawned` at rest | 0 |
| `draw_calls` per scene | baseline + 5%, once stable across 10 runs |

### 3.2 Soft, report-only (host, llvmpipe)

| Metric | Flag when |
|---|---|
| `paint_cpu_ms` p95 per scene | > 20% and > 0.5 ms worse |
| process + main-thread `cpu_ms` per scene | > 15% worse |
| `hwm_kb` | > 10% worse |
| first frame | > 20% and > 30 ms worse |
| `splash_done - first_frame` | outside 1140-2010 ms (full motion with content) |
| `elf_stripped_bytes` | > 32 KiB growth |
| clean/incremental build + test time | > 25% over median of last 10 CI runs |
| owned lines/tests/unwraps, vendored unsafe | trend only |

### 3.3 TV acceptance (release IPK, 5 runs/scene; (P) = provisional until first measurement)

| Check | Target |
|---|---|
| `paint_cpu_ms` p95, UI scenes | <= 6 ms (P) |
| `gpu_frame_ms` p95 (whole-frame timer query) | <= 10 ms (P) |
| `missed_pct` while animating (>25 ms gaps at 60 Hz) | <= 1%, never 3 consecutive (P) |
| worst frame after first visit to a page | <= 50 ms (P) |
| `input_to_swap_ms` | p95 <= 50 ms, max <= 100 ms (P) |
| button to light, 240 fps phone video, 20 presses | median <= 120 ms (P) |
| Detail open cached | response <= 50 ms, content <= 300 ms (P) |
| process start to first frame | <= 800 ms (P) |
| `splash_done - first_frame` | <= 2010 ms |
| idle UI | 0 frames (allow 1/min if clock redraws); <= 2% of one core (P) |
| idle wakeups | record now; <= 60/s after event-driven loop (P) |
| `playback_hidden` | 0 overlay draws after clear; <= 3% of one core (P) |
| overlay show/hide x10 | no visible video stutter; dropped frames unchanged |
| UI `hwm_kb` | <= 200 MB (P) |
| `soak` tour 2 to tour 10 | <= 5 MB PSS growth, 0 net threads (P) |
| `mem_available_kb` during playback | >= 250 MB (P) |

After the first valid 5-run TV set: use the stricter of the target and measured p95 + 15%; if the TV
already misses it, record debt and gate against further regression.

### 3.4 Scenes (emit one `profile scene=<name>` line per scene)

`startup`, `home_strip` (20 Right/Left), `home_rows`, `movies_grid` (held Down/Up), `detail_open`
(film + series, sources), `search` (type 5 chars), `playback_overlay` (show/hide x10, seek, picker,
stats), `playback_hidden` (60 s), `idle_home`, `idle_detail`, `soak` (10 tours).

### 3.5 Metrics to collect

Counters: `frames_presented`, `idle_frames`, `input_dropped`, `draw_calls`, `tex_uploads`,
`tex_upload_bytes`, `tex_live_bytes`, `threads_spawned`, `threads_peak`.

Timing: `paint_cpu_ms` p50/p95/max, `swap_ms` p95, `present_interval_ms` + `missed_pct` while
animating, `gpu_frame_ms` p50/p95, `input_to_swap_ms` p50/p95/max.

Process: `cpu_ms` (main thread + process) per scene, `wakeups_per_s`, `rss_kb`, `pss_kb`,
`private_dirty_kb`, `hwm_kb`; TV-only `mem_available_kb` + system CPU.

Size: `elf_stripped_bytes`, `assets_bytes`, `ipk_bytes`.

Metadata per run: git SHA + dirty, profile, `GL_RENDERER`, resolution, motion mode, cache mode
(cold/warm), run count, fixture version. Keep host and TV baselines separate. Cold = clear app
cache before every run x5; warm = one discarded prime then x5. Report median of per-run p95s +
min/max; omit p95 under 100 frames (report median + max); keep raw samples. Compare A/B/A/B and
call regression only when median exceeds threshold and ranges do not overlap.

## 4. Rollout

### Phase 1 - now, cheap and deterministic
- Fix harness defects 1-5 and 9; rename `frame_*` -> `paint_cpu_*`; drop whole-run `fps`.
- Delete the stale `docs/profile-baseline.txt`; re-record after Phase 2.
- Add wayland-feature tests to `xtask check`; add IPK-present/zero-baseline check.
- Add `legacy_fn_lines` ratchet (record lines for the 23 legacy functions).
- Wire `cargo deny check licenses bans sources` into the host CI job.
- Report `elf_stripped_bytes` and `assets_bytes`.

### Phase 2 - trustworthy scenes
- Local fixture source for catalog/meta/artwork (metadata already goes through `Http`; artwork
  needs a hook); fresh directory per run with fixed `settings.json`, `history.json`, `library.json`.
- State-driven key script (`splash done`/`page ready`/`settled`), fail on timeout/wrong page.
- Per-scene metric lines; counters and virtual-clock 16.667 ms mode for CI (Xvfb + llvmpipe).
- Sample `/proc` every 100 ms in one thread; buffer logs; final sample before teardown.
- Run report-only for 10 runs before gating `draw_calls`/idle/settling counters.

### Phase 3 - TV baseline
- Add TV-only `gpu_frame_ms` via `nuvio_gfx` timer query (whole frame, no `glFinish`; report
  "unsupported" if absent), playback overlay/hidden instrumentation, and `xtask profile --tv`
  log importer (or a trigger file if env vars do not reach a normal TV launch).
- Record the first TV baseline with 5 runs/scene; replace the (P) targets; store under
  `docs/profile-tv-baseline.txt`.
- Do this before any further motion work or the next large feature.

### Phase 4 - only if data justifies it
- Event-driven idle loop (block on Wayland fd + worker wake fd + next deadline instead of 2 ms
  sleep; lower playback poll rate only if the media session tolerates it).
- Split `draw_detail` and other hotspot functions if `paint_cpu_ms` misses target on TV.
- Layout caching; automated TV runs.

## 5. How these metrics could lie

| Risk | Guard |
|---|---|
| Broken/empty page is very fast | Assert expected page, item count and textures per scene |
| Skipped frames improve averages | Report missed frames, frame count and input latency together |
| Dropped inputs vanish from latency | Gate `input_dropped = 0` |
| Reduced motion or error exit shortens splash | Record motion mode and exit reason |
| Work moves to another thread | Report process + main-thread CPU |
| Work moves from RAM to GPU memory | Report RSS/PSS beside `tex_live_bytes` |
| Code moves outside owned dirs | Report vendored lines/unsafe; review new dirs |
| Lints silenced by group/`cfg_attr`/manifest | Count those as complexity allowances |
| Long functions split into meaningless helpers | Review total complexity, not only function length |
| Baselines updated to go green | Per-key reason in commit; one key at a time; report delta since last release |
| Profiling changes the result | Spot-check profiling off with video/system CPU |
| One TV stands for all TVs | State model + firmware; do not generalise |

## 6. Audit cleanup queue (from the full-codebase chisle audit)

Do these separately, in this order, re-measuring after each:
1. Restore the blank `docs/mockups/splash-host-first.png` proof (currently a 390-byte placeholder).
2. Prune superseded generated mockups (187.8 MB in `docs/mockups`, including rejected passes) and
   replace superseded design docs with short pointers.
3. Collapse the duplicated atomic-save + `now_secs` helpers in `library.rs`/`history.rs`/`prefs.rs`.
4. Delete dead `#[allow(dead_code)]` helpers and unused motion tokens; fix stale comments.
5. Deduplicate `crates/data` micro-helpers (`null_as_empty_list`, `signed_size`, auth headers,
   `post_raw`, `error_text`, skip bool).
6. Refactor `draw_detail` and the other recorded legacy hotspots, shrinking `#[expect]` count.
