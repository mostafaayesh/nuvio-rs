# Quality & complexity baseline

Measured 30 December 2026 on the working tree after Phase 1 of `docs/QUALITY-COST-PLAN.md`.
This ledger is the reference for `cargo xtask quality --check` and for human review of size,
complexity and safety trends. It is deliberately cheap to check; heavy analysers are local/periodic
tools (see "Local tools" below), not CI blockers.

## Enforced in CI (`cargo xtask quality --check`)

The machine baseline lives in `docs/quality-baseline.txt`. `xtask quality --update-baseline` writes
it deliberately; CI fails if any ratchet regresses:

| Ratchet | Baseline | Meaning |
|---|---:|---|
| `owned_unsafe` | 21 | `unsafe` tokens in `app/src`, `crates/data/src`, `crates/render/src`, `xtask/src` (must not increase; dropped from 22 when `nuvio_render` removed lamplight's GL externs) |
| `legacy_complexity_attrs` | 31 | `#[expect]`/`#[allow]` attributes for clippy complexity lints in owned code (must only shrink; existing debt uses `#[expect]` so fixing a function makes the build fail until the attribute is removed) |
| `lock_packages` | 201 | `[[package]]` count in `Cargo.lock`; a new dependency or workspace crate needs an explicit baseline update (`nuvio_render` added as workspace member) |
| `ipk_bytes` | 12,842,578 | current CI IPK (run `52821098741`), budget baseline + 64 KiB when an IPK is present (TV job); +101,040 B from the animated splash assets (`splash-kit.png` + `splash.png`) on top of 12,741,538. A zero baseline fails; local `--update-baseline` preserves recorded artifacts and the arm64 TV job fails if no IPK is present |
| `legacy_fn_lines` | per function | `docs/quality-legacy-lines.txt` records the line span of every function carrying a complexity `#[expect]`/`#[allow]`; none may grow more than 25 lines, and a new legacy function must be recorded deliberately |

Reported but not gated: source files/lines, owned test count, owned `.unwrap()` count, host
debug/release binary sizes, and in the TV job the staged `elf_stripped_bytes` and `assets_bytes`
(payload files excluding the binary; both read as 0 on the host and are preserved across local
baseline updates).

`cargo xtask check` additionally enforces:
- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo clippy -p nuvio-app --no-default-features --features wayland --all-targets -- -D warnings`
- `cargo test --workspace`
- `cargo test -p nuvio-app --no-default-features --features wayland`

The host CI job also runs `cargo deny check licenses bans sources` with `deny.toml`.

## Clippy complexity lints (workspace-wide)

Root `Cargo.toml` `[workspace.lints.clippy]` now adds:
`too_many_lines`, `too_many_arguments`, `cognitive_complexity`, `type_complexity` = `deny`.

Limits are clippy defaults: **100 lines**, **7 arguments**, **cognitive complexity 25**, complex
types denied. Clippy has no cyclomatic lint; `rust-code-analysis-cli` supplies cyclomatic numbers
locally.

23 legacy Nuvio-owned functions over limits (including the Wayland-only files) carry
`#[expect(clippy::…, reason = "legacy draw/handler function; split tracked in docs/QUALITY-BASELINE.md")]`
(31 total complexity allowances in owned code including the 8 pre-existing `too_many_arguments` allows).
Because they are `expect` (not `allow`), a refactored function below the limit makes the unused
expectation a compile error, forcing the debt list to shrink. **Do not add new expects/allows** for
complexity without a deliberate baseline update and review. Refactor `draw_detail` (787 lines) as
a standalone task, not as part of motion work.

Vendored engine crates and the os build script keep their existing exemptions; the new lints were
added to their exemptions so the strict policy applies to Nuvio-owned code. `crates/storage`
includes vendored service modules via `#[path]` and marks those modules exempt.

## Measured source baseline

| Metric | Value |
|---|---:|
| Rust files, all workspace source | 436 |
| Code lines, all workspace source | 300,997 |
| Nuvio-owned files (`app/src`, `crates/data/src`, `crates/render/src`, `xtask/src`) | 40 |
| Nuvio-owned code lines | 21,309 |
| Nuvio-owned `#[test]` count | 113 |
| Nuvio-owned `unsafe` tokens | 21 |
| Nuvio-owned `.unwrap()` occurrences | 58 (mostly tests) |
| Lexical complexity attributes (owned) | 31 |
| Legacy functions recorded (`docs/quality-legacy-lines.txt`) | 29 (5,483 lines total) |
| `Cargo.lock` packages | 201 |
| Workspace tests (working tree, `cargo test -p nuvio-app` + xtask etc.) | existing suite green |
| Host simulator debug binary | 113,088,080 B |
| Host simulator release binary | 3,604,144 B (down from 4,669,848 B after dropping resvg from the shipped icon path) |
| ARM IPK (CI artifact, run 52867922732) | `ipk_bytes` 12,412,206; `elf_stripped_bytes` 3,484,492; `assets_bytes` 19,037,018 |
| Host simulator dims / assets | debug 137,068,360 B; release 3,604,144 B; staged payload ~19 MB assets vs 3.48 MB stripped ARM ELF |

### Startup / memory reference (from `docs/PROFILING.md`, host llvmpipe, directional)

- First frame: ~164–189 ms; splash done ~1167–1204 ms clean / ~768 ms warm.
- RSS at 9 s ~179 MB; peak `VmHWM` ~204 MB. Host numbers include llvmpipe; TV measurement pending.
- Steady frames: 0.5–9 ms depending on page; page navigation adds transition frames then idles.
- Idle policy: damage-driven; `Tick` only while animating/loading/splash.

### Complexity hotspots (rust-code-analysis-cli 0.0.25, `app/src`, 944 functions)

App totals: cognitive 3096, cyclomatic 3836, SLOC 14,454 (includes tests).

| Function | Cognitive | Cyclomatic | SLOC |
|---|---:|---:|---:|
| `lamplight.rs draw_detail` | 313 | 153 | 826 |
| `screen.rs step` | 143 | 111 | 358 |
| `screen.rs step_detail_key` | 117 | 151 | 377 |
| `lamplight.rs draw_search` | 95 | 49 | 301 |
| `screen.rs handle_pointer` | 94 | 41 | 148 |
| `controls.rs tick` | 76 | 60 | 161 |
| `torbox_ui.rs on_action` | 60 | 53 | 168 |
| `controls.rs on_key` | 55 | 82 | 312 |
| `lamplight.rs draw_detail_row` | 52 | 34 | 158 |
| `lamplight.rs pointer_detail` | 52 | 26 | 98 |

These are the split candidates when touching those screens; new motion helpers must stay
cognitive ≤ 15 / cyclomatic ≤ 15 / ≤ 60 logical lines by review, even though clippy's hard gate is
the default 100 / 25 (tighter review margin for motion code).

## Local tool map (from ipod-os, adapted; not required in CI)

| Area | Command / tool | When |
|---|---|---|
| Complexity + SLOC | `rust-code-analysis-cli -m -p app/src -I '*.rs' -O json -o <dir>` | Each milestone / hotspot review |
| Unsafe surface | `cargo geiger` | Before/after touching FFI/platform code |
| Unused deps | `cargo machete` | After dependency changes |
| Licences / sources / advisories | `cargo deny check licenses bans sources`; `cargo deny check advisories`; `cargo audit` | Dependency changes / periodically |
| Feature matrix | `cargo hack check -p nuvio-app --each-feature` (or explicit default + `wayland`) | Feature changes |
| Test speed | `cargo nextest run --workspace` | Local loop / large changes |
| Coverage | `cargo llvm-cov --workspace` (or changed crates) | When adding logic/paths |
| Mutation | `cargo mutants -p nuvio-app` (targeted file) | Pure logic such as motion/settings |
| Binary bloat | `cargo bloat --release`, `cargo llvm-lines` | Before/after large generic/UI additions |
| Stack frames | clippy `large_stack_frames` (manual/local; nursery lint, not enabled workspace-wide) | New large locals / UI buffers |

Tools are optional and may be absent on a given WSL install (`tokei`, `machete`, `deny`, `nextest`,
`llvm-cov`, `mutants`, `bloat`, `llvm-lines` were missing on 30 Dec 2026; `rust-code-analysis-cli`
and `cargo-geiger` were available). CI relies only on cargo/rustup and `xtask quality`.

## Rules for adding cost

1. No new crate dependency without an explicit `docs/quality-baseline.txt` update and a reason in
   the commit message.
2. No new `unsafe` in owned crates; new motion/UI logic is safe Rust.
3. New functions must pass the clippy thresholds without `#[expect]`/`#[allow]`; split instead.
4. Every added metric or check must be cheap and deterministic; heavy external tools stay local
   and are recorded here, not wired into the required CI path.
5. Size/startup regressions are reported by `xtask quality`; IPK growth is capped at +64 KiB over
   baseline unless the baseline is deliberately raised with a measured reason.

## 2026-12-30 cleanup

- TorBoxModel::search_results is now Arc<Vec<MetaPreview>> so Search/Results frames clone an Arc instead of the whole result list every frame (screen.rs and draw_search).
- Icon masks use luma=255, alpha=coverage in the shared atlas; top bar is a cached layer (FrameCache).
- Render fast paths: opaque full-canvas ramp draws with blending disabled; square opaque flat/ramp fills skip blending; card/rounded edges still blend for AA.

