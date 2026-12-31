# Rendering optimisation research and graphics-crate proposal

Status: research + architecture proposal (2026-12-30). R1 texture work started: text masks are
alpha-only and opaque artwork uploads as RGB8 (see §6). Remaining renderer code is unchanged.
Measured facts come from the current renderer (see `docs/ARCHITECTURE.md`, `docs/PROFILING.md`).
Every target here must be re-measured on the TV (Mali-G57, webOS 9.2.4) before it is claimed.

## 1. What the current renderer is

- `nuvio_gfx` is the low-level GLES2 renderer: synchronously issues `glDrawArrays` per
  quad, links special shader variants (`fs_flat`, `fs_tex`, `fs_img`, `fs_glass`, …), has a
  card splitter for resting cards, screen-`scissor` clipping, an overdraw ledger, a texture
  ledger, a per-string text texture cache (`TCACHE`, 160 slots on TV / 480 on host), and
  texture upload/delete helpers.
- `app/src/lamplight.rs` is an immediate-mode UI: each presented frame rebuilds and immediately
  draws the whole page (canvas, backdrop, chrome, cards, posters, text), and the app keeps its
  own GPU texture caches (`plates` full+rest, `skies`, `stills`, `logos`, LRU capped at
  28/4/15/4).
- Idle is damage-driven: no frame is presented when nothing changes. Animations redraw the whole
  page every frame.
- Binary work already removed the SVG parser from the shipped app: icons are pre-rendered alpha
  masks, but they are still decoded/uploaded as RGBA (4 bytes/px) and the text cache uploads RGBA
  masks too.

## 2. What the literature and production renderers do

Sources:

- Arm Mali Performance 3 — `EGL_BUFFER_PRESERVED`, `EGL_KHR_partial_update`,
  `EGL_KHR_swap_buffers_with_damage`, `EGL_EXT_buffer_age`
  <https://developer.arm.com/community/arm-community-blogs/b/mobile-graphics-and-gaming-blog/posts/mali-performance-3-is-egl_5f00_buffer_5f00_preserved-a-good-thing>
- Arm Mali GPU Best Practices (PDF)
  <https://armkeil.blob.core.windows.net/developer/Arm%20Developer%20Community/PDF/Arm%20Mali%20GPU%20Best%20Practices.pdf>
- Arm, Optimization advice for graphics content on mobile devices (2024)
  <https://documentation-service.arm.com/static/65952df1159ca73387227425>
- Mozilla WebRender: Batching <https://mozillagfx.wordpress.com/2018/11/21/webrender-batching/>
- Mozilla WebRender: Picture Caching <https://mozillagfx.wordpress.com/2018/11/02/webrender-picture-caching>
- Firefox Rendering Overview (picture cache slices/tiles)
  <https://firefox-source-docs.mozilla.org/gfx/RenderingOverview.html>
- Flutter Impeller overview <https://docs.flutter.dev/perf/impeller>
- Flutter Impeller — working around no UBOs in OpenGL ES 2.0
  <https://github.com/flutter/flutter/blob/master/docs/engine/impeller/docs/ubo_gles2.md>
- Flutter Impeller — writing efficient shaders
  <https://github.com/flutter/flutter/blob/master/docs/engine/impeller/docs/shader_optimization.md>
- Android RenderNode API reference
  <https://developer.android.com/reference/android/graphics/RenderNode>
- AOSP Internals — Graphics & Render Pipeline (DisplayList, RenderNode, CachedSet/flattening)
  <https://aospbooks.github.io/aosp-internal-book/13-graphics-render-pipeline>
- Android hardware-acceleration guidance (overdraw, object reuse, alpha layers)
  <https://developer.android.com/topic/performance/hardware-accel>

### 2.1 Tile-based rendering means full-frame redraw is not free

Arm's Mali guides: on a tile-based GPU the framebuffer lives in tile memory during the frame.
A full clear at the start is cheap (and required when an entire frame will be overwritten on
`EGL_BUFFER_PRESERVED` surfaces), but blending, large transparent layers and full-screen
overdraw are fragment-bound costs that accumulate per tile. Key rules from Arm:

- Always disable blending for known-opaque draws; never "disable" blending by setting alpha to
  1.0 with blending still enabled.
- Split large UI elements into opaque and transparent parts where possible (opaque parts can
  use early depth/FPK to remove overdrawn fragments).
- Prefer low-precision/compact texture formats; use alpha-only/luminance for masks; ETC/ASTC
  for static compressed resources.
- Do not enable `EGL_BUFFER_PRESERVED` or partial-update extensions unless the renderer is
  designed for them and actually renders partial regions; on a full-frame renderer they add
  cost.
- `EGL_KHR_partial_update` tells the driver which tile regions are changed; its companion
  `EGL_KHR_swap_buffers_with_damage` tells the compositor the same. Arm recommends both
  together, with the damage rectangles computed from frame-to-frame changes. They are designed
  for N-buffered systems: you pass the buffer age (`EGL_EXT_buffer_age`, or tile-availability
  information from partial update) and the damaged regions; the driver still has to preserve
  those regions for the third buffer unless the buffer model is understood.

### 2.2 Picture/layer caching is how UI renderers avoid redrawing static pixels

- WebRender represents a scene as a tree of **pictures** and only caches a picture when its
  cost model says it is profitable. Cached pictures are tiles with dependency tracking; changes
  invalidate only affected tiles, and tiles subdivide/recombine depending on churn.
- Flutter's **raster cache** snapshots stable subtrees into textures after they have been drawn
  unchanged for several frames (`kMinimumRendersBeforeCachingFilterLayer = 3`), and explicitly
  warns that raster-cache entries cost GPU memory; it also bounds creations per frame
  (`kDefaultPictureAndDisplayListCacheLimitPerFrame = 3`) to avoid jank.
- Android hwui uses **RenderNodes + DisplayLists**, flattens quiet layers (`CachedSet`, 150 ms
  inactive timeout) into single buffers, and reuses display lists unless content changes.
- Common pattern: record a retained display list, hash/invalidate by dependencies, cache only
  layers that survive several frames, and evict under a strict GPU-memory budget. Never cache
  moving/animated layers.

### 2.3 Batching and atlases

- WebRender's batching article: a GPU draw call should submit as many compatible primitives as
  possible; split opaque and blended work (opaque items can be reordered; blended items must
  respect overlap order), and group primitives by shader/texture set.
- Android hwui/Skia uses glyph and sprite **atlases** and `drawAtlas` to turn N sprites into one
  draw call; per-sprite draws hit the driver state-change ceiling before fill rate on weak CPUs.
- WebRender/Impeller both track texture sets per batch so one `glBindTexture`/pipeline change
  covers a whole batch.

### 2.4 GLES2 pipeline-state discipline

- Impeller compiles all shaders and builds pipeline state objects up front (predictable
  performance), and on GLES2 emulates uniform buffers: reflection metadata is generated offline,
  active uniforms are queried once per linked program, and per-draw data comes from a packed
  host buffer copied to `glUniform*` in one pass. Its shader guide warns that branches have
  architecture-dependent costs; always profile on the target GPU. Our `fs_img.frag` already
  uses an early-out for card interiors (documented from a Mali-T820 measurement); keep that
  pattern for interior/edge regions and avoid adding full-screen branches.
- Arm specifically calls out unreferenced/precision issues and texture bandwidth: sample the
  smallest texture that gives adequate quality, prefer alpha-only where possible, and avoid
  re-uploading textures every frame.

### 2.5 Allocation discipline on the CPU side

- Android performance guidance: don't allocate render objects in draw methods; reuse mutable
  objects and mutate instead of reallocating; avoid alpha layers where a per-draw alpha works.
- Our app currently allocates `String`s and clones `Vec`s inside several draw functions every
  animating frame (`focus_view`, facts/labels, `row_items().to_vec()`). This is small on host
  but costs on a weak TV CPU during 60 fps springs.

## 3. What is most promising for Nuvio (ranked)

| # | Technique | Expected win | Risk / cost | Ready? |
|---|---|---|---|---|
| 1 | **Alpha-only icon + glyph textures** (GL_ALPHA / `LUMINANCE`/`ALPHA` shader variant; 1 byte/px instead of 4) | Text cache and icons are mask-only: up to ~4× less texture memory and upload bytes; faster `init`/first-use uploads | Need an alpha-mask shader variant or swizzle path for text/icons; pin tests | High: do first (contained in `nuvio_gfx` + `nuvio_ui`) |
| 2 | **Remove the duplicate full/rest poster texture** by grading rest posters in the fragment shader with a uniform (the rest grade is a fixed 3×3 colour matrix + lift) | Half the poster VRAM (~9.7 MB at 28 posters), half poster upload time; CPU `grade_rest` loop gone | Needs grade uniform through `fs_tex`/`fs_img`; shader-source pin tests must be updated deliberately | High: second |
| 3 | **Batching of simple quads** into one vertex buffer per program/texture/opaque-state; poster/icons/glyph atlas where profitable | Fewer `glDrawArrays`/uniform calls; lowers CPU per frame on TV | New command recorder + vertex layout; atlas allocator needed before poster batching; start with quads sharing a texture | Medium: after 1/2 |
| 4 | **Opaque/blended split + disable blend for opaque draws; skip full-screen clear when the canvas is opaque full-bleed** | Removes tile-buffer read cost for the canvas/backdrop/cards' opaque regions; Arm FPK early-kill on covered pixels | Needs a per-command opaque flag in `nuvio_gfx`; pin tests | Medium: low risk incremental |
| 5 | **Retained layer / picture cache** for static page layers (Home backdrop+chrome+open card while only the poster strip moves; Detail hero/sheet; grid chrome) | Skips most of the per-frame draw list and overdraw on animation frames; the static layer becomes one textured quad | FBO cache memory (1080p RGBA = 8.3 MB per full-screen layer), invalidation dependency hashing, promotion threshold (2-3 frames), eviction budget | High value but medium complexity: use new render-planning crate |
| 6 | **Damage tracking + EGL partial update** (`EGL_KHR_partial_update` + `eglSwapBuffersWithDamageKHR`) | Only changed tiles are rendered during springs/fades; Arm documents this as the main TBR UI win | Requires support on the webOS EGL surface/compositor; must probe extensions on the TV first and fall back safely; needs raw EGL handles through `webos_wayland` or a small extension bump | Research spike on TV required before implementation |
| 7 | **RGB565/ETC/ASTC texture formats** for opaque art (RGB565 for rest textures or static assets; ETC1/ASTC for offline assets) | 2–4× texture memory/bandwidth for opaque images | RGB565 banding on photos; runtime hardware ETC encoding is slow on TV CPU; ASTC/ETC2 availability depends on GLES extensions (device advertises GLES 3.2, context is ES2) | Conditional on TV `glGetString(GL_EXTENSIONS)` probe |
| 8 | **Display-list recording + per-frame arena (no per-frame String/Vec allocations); packed uniforms** (Impeller GLES2 pattern) | Lower CPU frame cost and jitter | Larger refactor of `lamplight` draw functions; preserve immediate-mode semantics while recording | Pair with item 5 crate |
| 9 | **Separate UI thread / render thread** (Android hwui, Flutter) | Input/UI jank isolation on slow panels | Extra thread + synchronization on a 1-thread-bound GLES2 driver, latency risk on TV; not justified until profiles show UI-thread blocking | Defer |

Explicitly rejected for now: tri-buffer preservation hacks, MSAA/FXAA (not needed for 1:1 UI),
mipmaps for NPOT UI textures (GLES2 NPOT mipmaps unsupported on many drivers; causes aliasing
when minified), per-frame readbacks (sync stall), depth buffer (2D UI has no occlusion order
benefit on Mali without careful front-to-back sorting), and moving to GLES3/EGL 1.5 (webOS
compositor integration depends on the ES2 path that is already proven).

## 4. Crate organisation: use a new `nuvio_render` crate, keep `nuvio_gfx` as the low-level backend

`nuvio_gfx` is a large vendored descendant (shader pin tests, legacy naming, blanket clippy
allowance, immediate calls into GL). Putting retained layers, atlasing, batching, damage and
frame-planning into it would fight its pin tests and mix two concerns. The app also keeps
GPU-cache policy in `lamplight.rs` (`plates/skies/stills/logos`), which is the real renderer
state and should move out of the screen code.

Proposed layout:

```
crates/render/                 (nuvio_render, new; pure Rust over nuvio_gfx calls)
  src/lib.rs                   Renderer facade: begin_frame, submit(DisplayList), end_frame
  src/cmd.rs                   DisplayList / DrawCmd { rect, rrect, tex, uv, tint, blend, layer, cache_key }
  src/batch.rs                 Opaque/blended partitioning; batches keyed by program + texture set; one vertex buffer per batch
  src/atlas.rs                 Dynamic atlas (posters/icons/glyphs), sub-rect upload, LRU + byte budget
  src/cache.rs                 Layer/picture cache: dependency hash, promotion after N stable frames, FBO tiles/layers, eviction budget
  src/damage.rs                Dirty-rect union from command/layer changes; capability-gated partial-update hook
  src/stats.rs                 draw_calls, vertices, uploads/bytes, live texture bytes, cache hit/miss, overdraw estimate
  src/backend.rs               Backend trait implemented by nuvio_gfx; future Tizen/wgpu backend
```

* `app/src/lamplight.rs` keeps UI state and builds a `DisplayList` (or uses an existing
  `Painter` recording pass) instead of issuing GL calls per frame.
* `nuvio_gfx` stays the proven GLES2 backend: shaders, `upload_rgba`, `delete_tex`, FBO helpers,
  scissor/clip, text. New low-level needs (`upload_alpha`, `upload_rgb565`, `set_blend`,
  `draw_batch`, `frame_begin/end`) are added there behind narrow APIs.
* `nuvio_render` starts with the cheap wins (1, 2, 4) behind existing calls and grows batching,
  atlas, layer cache, damage in reviewable slices; anything requiring TV capability probes is
  gated by a runtime feature check.

## 5. Suggested implementation order and acceptance criteria

1. **R0 — measure and instrument first** (uses existing `profile` infrastructure): emit
   per-scene `paint_cpu_ms`, `draw_calls`, `tex_uploads/bytes`, `tex_live_bytes`, `gpu_frame_ms`
   (TV via `GL_EXT_disjoint_timer_query` if present), and `idle_frames`. Probe
   `glGetString(GL_EXTENSIONS)` and EGL extensions (`EGL_KHR_partial_update`,
   `EGL_KHR_swap_buffers_with_damage`, `EGL_EXT_buffer_age`, `GL_OES_compressed_ETC1_RGB8_texture`,
   `GL_KHR_texture_compression_astc_ldr`) on the TV and record the result in this doc.
2. **R1 — texture substance**: alpha-only text/icon textures + shader-matrix rest grade (remove
   duplicate poster textures). Acceptance: texture bytes lower by ≥50% for text/icon cache and
   posters; host + TV screenshots byte-compare visual parity; no new draw calls.
3. **R2 — `nuvio_render` skeleton**: move texture-residency policy (`plates/skies/stills/logos`)
   and command list into `nuvio_render`; add stats counters. Acceptance: same frames on host,
   counters visible in `nuvio-profile.log`.
4. **R3 — batching and opaque state**: record simple quads and flush per program/texture/opaque
   batch; disable blend for opaque canvas/full panels; skip clear when opaque canvas covers the
   screen. Acceptance: draw calls per animated frame reduced, TV `gpu_frame_ms` down, no visual
   diff.
5. **R4 — picture cache for static layers**: promote stable static layers after 2–3 unchanged
   frames; hard cap cache memory (start ≤ 1 full-screen 1080p RGBA layer + tiles, evict LRU).
   Acceptance: Home strip animation and Detail open/close show fewer bytes shaded; cache hit
   ratio and memory reported; no regression on first frame or idle.
6. **R5 — damage/partial update** only if the TV probe reports the EGL extensions and a small
   test shows correct output under the webOS compositor; otherwise keep full-frame swap.
7. **R6 — text atlas / packed uniforms / UI-thread decoupling** only if TV profiles still show
   CPU hotspots after R1–R4.

Every step is checked with `cargo xtask check`, `cargo xtask quality --check`, host profile
before/after, and a TV run when the user authorises one. Keep the existing `#![allow(clippy::all)]`
vendored surface untouched; new crate code follows the owned-code strict lints.

## 6. R1 implementation log (2026-12-30)

Done in the first R1 slice:

- **Text masks are alpha-only.** `nuvio_gfx::gfx::upload_alpha` uploads a tightly packed 1-byte
  coverage plane as GL_ALPHA (alignment 1, LINEAR, CLAMP_TO_EDGE; ledger bytes = w*h*1).
  `text_tex_miss` extracts the alpha plane from both the single-face surface (row-by-row reading
  the real SDL pitch) and the run-composited RGBA buffer, then uploads that instead of RGBA8.
  All three text shaders (`fs_text`, `fs_text_fade`, `fs_text_ink`) sample only `.a`, so no shader
  change was needed. Text cache GPU memory and upload traffic drop 4×; the padded-stride RGBA
  repack buffer is gone too.
- **Opaque artwork uploads as RGB8.** `nuvio_gfx::gfx::upload_rgb` (GL_RGB, 3 bytes/px, ledger
  bytes = w*h*3) is used by `lamplight::upload_linear` whenever every pixel is alpha=255
  (`opaque_rgb`); translucent logos and any PNG with transparency fall back to RGBA8. Posters
  (full + rest), backdrops (skies) and episode stills are opaque, so their GPU memory and upload
  traffic drop 25% with no colour loss (~9 MB less at the current 28-plate / 4-sky / 15-still
  caps). Unit test: `opaque_rgb_strips_alpha_only_when_every_pixel_is_opaque`.
- **Icons intentionally stay RGBA8 masks.** `fs_img`/`fs_tex` multiply `c.rgb * tint.rgb`, so a
  GL_ALPHA texture (rgb=0) would render black. Icons are already pre-rendered PNG masks and are
  few/small; moving them to a mask shader variant belongs with the atlas work in `nuvio_render`.
- **Deferred to `nuvio_render`:** grading rest posters in the fragment shader (removes the
  duplicate `rest` texture, ~9.7 MB at 28 plates) needs a new uniform threaded through the
  pinned `fs_img`/`fs_tex` programs and their host-readiness tests; doing that inside `nuvio_gfx`
  is more invasive than the 25% RGB saving and belongs with the display-list/cache crate.

Verified: `nuvio_gfx` 304 tests, `nuvio_ui` 2032 tests, `nuvio-app` 50 tests, workspace +
wayland clippy clean, host release profile smoke run renders Home/Detail frames. TV visual parity
still needs the next authorised TV run (especially GL_ALPHA text and GL_RGB artwork on Mali).

## 7. R2 skeleton implemented (2026-12-30)

New workspace crate **`crates/render` (`nuvio_render`)**, `#![forbid(unsafe_code)]`, strict owned
lints, dependency only on `nuvio_gfx`. First slice moves the artwork texture-residency and upload
policy out of `app/src/lamplight.rs`:

- `TextureCache`: plates (full+rest), skies, stills, logos; `upload_plate/upload_sky/upload_still/
  upload_logo`; `touch_plate/touch_sky/touch_still/touch_logo` LRU clocks; `has_*`; `counts()`;
  `trim(sky_shown, sky_target) -> Evictions` evicts LRU entries and calls `delete_tex` itself.
  The app keeps only the CPU/network `ArtStore` queues and clears its `uploaded_*` sets from the
  returned eviction ids.
- `upload_art` + `opaque_rgb` (moved from lamplight; splash upload uses `nuvio_render::upload_art`)
  centralize RGB8/RGBA8 selection.
- `stats()` / `nuvio_render::Stats`: `art_uploads`, `art_upload_bytes` plus `nuvio_gfx` ledger
  `live_textures`/`live_texture_bytes`. `app/src/profile.rs` writes them into the profile summary
  (`art_uploads`, `art_upload_bytes`, `live_textures`, `live_texture_bytes`), so
  `cargo xtask profile` compares them automatically. The workspace `OWNED_DIRS` now includes
  `crates/render/src`; adding the crate also removed lamplight's direct GL externs (owned unsafe
  22 → 21).

Next in R2: display-list recording and batching (opaque/blended split, simple-quad vertex buffer,
texture atlas), then the in-shader rest grade. TV baseline still gates partial update/damage.

### R2 batching slice (same day)

- `nuvio_gfx::gfx::draw_rect_batch(verts, quads, bounds)` + optional `vs_batch_rect.vert` /
  `fs_batch_rect.frag` linked lazily (`warm_rect_batch`, `rect_batch_ready`, `rect_batch_allowed`):
  one client-side-array triangle list draws N rounded-rect gradient fills in a single
  `glDrawArrays`; the global quad VBO and attribute 0 are restored afterwards. Shape is per-vertex
  (`a_local`, `a_shape`), colours per-vertex (`a_top`, `a_bot`), SDF coverage `clamp(0.5 - d)` in
  `.a` only (same straight-alpha convention as `fs_src.frag`).
- `nuvio_render::RectSprite` + `draw_rects(&[RectSprite])` build the 16-float vertex stream and
  return `false` when the batch program is unavailable or `gfx::rect_batch_allowed()` reports a
  rounded clip/mask, so callers can fall back cleanly. `Painter::rect_batch` applies the same
  `place`/`c` transforms as `Painter::rect`.
- Wired into the Search keyboard: all key fills are collected and drawn in one batch before the
  rings and labels (57 fill draws → 1 on the Search screen; rings/text unchanged). The minimal
  fallback draws each key individually if batching is unavailable. Host: `cargo test -p nuvio_gfx
  --lib` 304, `nuvio_render` 2, workspace clippy clean; simulator Search boot verified no log errors
  (visual TV parity pending).
- **On-TV fix (2026-12-30):** the first TV run of the batch on the ES3 context showed missing key
  fills (black focused label, no orange pill, sparse artifact dots). Root cause: the batch used
  client-side vertex arrays (`glBindBuffer(ARRAY_BUFFER, 0)` + CPU pointers), which are **valid in
  ES2 but invalid in ES3** (the context we now successfully request): the attribute pointers failed
  and the triangle list drew degenerate geometry. `draw_rect_batch` now uploads the vertex stream
  into a dedicated `BATCH_VBO` (`glBufferData` `GL_DYNAMIC_DRAW`), binds it for the draw, then
  restores the global quad VBO and attribute 0; it also checks `glGetError` and permanently falls
  back to single-rect draws if the batch draw errors. Search poster fan-out was also reduced back
  to a single poster worker and a single metadata-prefetch worker: eight parallel TLS fetches +
  decodes ran at once on the TV after a search and slowed poster appearance/repaint; the TV path
  is keep-alive/thread-poor, so the warm-up stays sequential while catalog/search halves remain
  concurrent (two requests each).
**R2 batcher started**: see §7 for `TextureCache`/stats; batched rounded-rect fill draws the
Search keyboard's 57 key fills in one call (`nuvio_render::draw_rects` → `nuvio_gfx::gfx::
draw_rect_batch`, `Painter::rect_batch`), with a per-key fallback when the batch program or
rounded clip state disallows batching.

## 8. Does GLES 3.2 fit? (assessment of the AI-generated ES3 follow-up)

Yes — as an **optional, capability-gated backend upgrade**, not as the primary optimisation and
not as a big-bang shader rewrite. It fits naturally inside `nuvio_render` as backend capabilities
over `nuvio_gfx`.

Facts checked in this repo:

- `webos-wayland/src/gl.rs` currently asks for `EGL_RENDERABLE_TYPE = EGL_OPENGL_ES2_BIT` and
  `EGL_CONTEXT_CLIENT_VERSION = 2`; the TV probe earlier reported EGL 1.4 + GLES 3.2. Requesting
  ES3 therefore needs a `webos-wayland` change (ES3 config/context attempt + ES2 fallback, bump
  the pinned rev). Probe `EGL_EXTENSIONS` for `EGL_KHR_create_context`/`EGL_OPENGL_ES3_BIT_KHR`
  first; do not assume the driver accepts `EGL_CONTEXT_CLIENT_VERSION = 3` on an EGL 1.4 display.
- **An ES3 context is not automatically compatible with our current uploads.** ES3 removed the
  unsized `GL_ALPHA` internal format used by R1 text masks and prefers sized formats. Switching
  contexts requires updating `upload_alpha` (e.g. `GL_R8` + `GL_RED` + `GL_TEXTURE_SWIZZLE_*` so
  shaders can keep reading `.a`, or `.r`), `upload_rgb` (`GL_RGB8`), and `upload_rgba`
  (`GL_RGBA8`) before the first ES3 frame; otherwise text/icons can fail silently.
- ESSL 1.00 (`#version 100`) shaders remain accepted in an ES3 context, so the context switch can
  land first with the existing shaders and be verified visually before converting any shader to
  `#version 300 es`.

What ES3 would actually buy this app, versus ES2:

| ES3 feature | Fit | Notes |
|---|---|---|
| VAOs, `glDrawArraysInstanced`, `glMapBufferRange` | Good | Makes the `nuvio_render` batcher cleaner/faster; a simple batched VBO already works on ES2, so do batching first and use ES3 where it removes per-draw overhead |
| UBOs | Conditional | Requires `#version 300 es` shaders; helpful if packed uniforms show up as a TV CPU hotspot, not worth converting all pinned shaders just for this |
| ETC2 (core in ES3) | Good for static assets | Compress icon atlas/static UI art; **remote posters/backdrops are arbitrary downloads** and cannot be offline-compressed — runtime ETC2 encode on the TV CPU is likely too slow |
| `glInvalidateFramebuffer` | Small | Useful for FBO layer-cache tiles when discarded; no depth/stencil buffers on the swap surface so little to gain there |
| Sized texture formats (`R8`, `RGB8`, `RGBA8`) | Required for ES3 | Tight, well-defined storage; pairs with the R1 alpha/RGB upload work |
| `GL_EXT_disjoint_timer_query` | Profiling only | Extension, not core ES3; still probe separately for TV GPU timing |

The quoted ES3 summary is broadly right on context setup, ESSL 1.00 compatibility and the
feature list. Two corrections: (a) the alpha-format breakage above is a concrete R1 regression
risk unless handled; (b) `glInvalidateFramebuffer`/ASTC/timer queries are secondary wins — the
dominant GPU costs remain overdraw/layer redraw and, if the EGL extensions are present,
partial-update damage, which are independent of ES3.

Recommended ordering: R2 batcher on ES2 (works today) → ES3 context probe/fallback slice in
`webos-wayland` + sized-format upload fix → measure TV `gpu_frame_ms`/CPU → adopt VAO/instancing/
ETC2 only where the TV profile shows a win. Keep ES2 as the guaranteed fallback path.

### ES3 slice implemented (2026-12-30)

- `webos-wayland` `8b86ec5` (pushed, pinned in `app/Cargo.toml`): `GlContext::new` now tries
  `eglChooseConfig(EGL_OPENGL_ES3_BIT_KHR)` + `eglCreateContext(EGL_CONTEXT_CLIENT_VERSION = 3)`
  + `eglMakeCurrent` first (`try_create_es3`); any failure destroys its own surface/context and
  falls through to the existing ES2 config/context on the same display.
- `nuvio_gfx::gfx` detects the context once via `glGetString(GL_VERSION)` (cached `AtomicU8`;
  host-test inert boundary returns null → ES2): `upload_alpha` uses `GL_R8` + `GL_RED` with
  `GL_TEXTURE_SWIZZLE_A = GL_RED` so the existing text shaders still read `.a`; `upload_rgb` uses
  `GL_RGB8`; `upload_rgba` uses `GL_RGBA8`; ES2 keeps `GL_ALPHA`/`GL_RGB`/`GL_RGBA`.
- ESSL 1.00 shaders remain unchanged and are valid in ES3 contexts. TV runtime verification of
  the ES3 context, R8-swizzle text and RGB8 artwork remains required in the next authorised TV run;
  `GlContext` still works on ES2 if the driver refuses ES3.

## 9. Post-TV fixes and R3 texture slices (2026-12-30)

- **VBO batch fix:** `draw_rect_batch` uses a dedicated dynamic VBO (client arrays are invalid in
  ES3); on any `glGetError` it disables itself and falls back to single-rect draws. Poster/still/
  metadata prefetch are back to one worker each (the 4-way fan-out starved the TV).
- **#1 rest grade in shader:** `nuvio_gfx::gfx::draw_rest_image` (new optional `vs_rest_img.vert` /
  `fs_rest_img.frag`, VBO quad) samples the single full-colour poster texture, applies the exact
  Dusk rest grade (luma/desaturation 0.70, per-channel 0.68/0.735/0.80, +5/+9/+14) and the rounded
  cover mask in the fragment shader. `nuvio_render::TextureCache` now stores/evicts one texture
  per poster; `upload_plate` takes only `full`; app `build_plate` no longer clones + CPU-grades a
  rest copy. `Painter::tex_rest` returns false when the program or clip state disallows it, and
  the caller falls back to the ordinary full-colour `tex` draw. Saves one full poster texture per
  title (~9.7 MB at 28 plates) and removes the CPU grade/decode duplicate work.
- **#2 icon masks half-size:** icons already ship as 224 px coverage PNGs; they now upload as
  2-byte `(coverage, coverage)` masks through `upload_mask`: ES2 `GL_LUMINANCE_ALPHA` samples
  `(L,L,L,A)`, ES3 `GL_RG8` swizzles `(R,R,R,G)` so the existing image shader's `c.rgb*u_tint`
  and `.a` coverage paths work unchanged with no shader edits. Icon GPU memory/upload halves vs
  RGBA8; the ledger counts 2 bytes/texel (`specified_mask`). `nuvio_ui::icons` `resample_alpha`/
  `downsample_alpha` emit the 2-byte pair and the PNG-mask test covers it.

## 10. CPU hygiene slice

- Home no longer clones the entire row of MetaPreviews every frame: only the next six resting
  titles after focus are cloned out of the model, and the loop iterates that small window.
- Painter::rect_batch and 
uvio_render::draw_rects reuse thread-local sprite/vertex buffers
  instead of allocating a new Vec every redraw (Search keyboard typing/focus animations).
- Resting-poster draws (draw_rest_image) use a fixed stack vertex array; no heap allocation per
  poster.

## 11. Opaque flat/ramp blend skip (#4 slice)

- draw_flat and draw_ramp (the dedicated undithered flat/ramp programs for square rects) now
  call glDisable(GL_BLEND) around the draw when the fill is fully opaque (flat alpha >= 1, or both
  ramp stops alpha >= 1) and re-enable it after: opaque scrims/backgrounds write RGB directly
  instead of paying tile-buffer blend read-modify-write. Translucent fills and the fallback/SDF
  paths are unchanged; host gfx tests stay 304/304.

## 12. TV screenshot root cause: unbound attribute locations

The 20:40 TV Search screenshot showed every key ring/label drawn but **no fills at all** (including
the focused key's orange pill, whose `INK` label therefore disappeared on the dark sheet). The
VBO was bound and no GL error fired; the remaining defect was that `link_optional_program` only
bound `a_pos` (location 0) — the other attributes (`a_local`, `a_shape`, `a_top`, `a_bot` for the
rect batch; `a_local`, `a_uv` for the rest-poster image) took linker-chosen locations, which on
Mali did not match the attribute pointers we enabled. `link_optional_program_attrs` binds every
attribute explicitly before link, and both new programs use it. (The same robustness fix applies
to the in-shader rest-poster program.)

## 13. Icon atlas + textured batch + retained top-bar layer (#5 + #3 slice)

- Built-in/package icon masks upload into one shared two-byte RG8/LUMINANCE_ALPHA atlas
  (`mask_atlas_create`/`mask_atlas_upload`, 1024px on TV, 2048px supersampled sim) with shelf
  packing; masks store `(luma=white, alpha=coverage)` so tint multiplication stays correct.
- New `vs_tex_batch`/`fs_tex_batch` shader and `draw_tex_batch`/`nuvio_render::draw_tex_quads`
  draw many textured quads from one atlas texture in one vertex-buffer call. Icon draws queue
  during a page frame (`icons::begin_batch`/`flush_batch` in `screen.rs`) and flush before the
  pointer cursor; playback controls and tests keep the immediate path.
- `State` retains the top bar in a `FrameCache` region (96,36 1728x76) keyed on active section,
  bar focus, pill spring position and clock; unchanged frames draw the cached premultiplied layer
  as one quad, invalidating when those inputs or the cache miss change.

