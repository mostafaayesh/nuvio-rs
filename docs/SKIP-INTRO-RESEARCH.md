# Skip intro / skip outro / next episode — research

Research date: 30 December 2026. Status: implemented (30 December 2026) — see `docs/SKIP-INTRO-DESIGN.md` and `docs/SKIP-INTRO-RESEARCH.md` data path notes. IntroDB lookups and auto-play next episode default on, each with a Settings toggle; Settings carries the IntroDB ODbL credit.

## 1. What the original JS Nuvio app does

The JS app in `NuvioTVSmart` already has a complete skip-intro / next-episode model
(`js/data/repository/skipIntroRepository.js`, `js/core/player/skipIntervalRules.js`,
`js/ui/screens/player/playerScreenMethods-08-update-active-skip-interval.js`,
`playerScreenMethods-09-render-skip-intro-button.js`, `nextEpisodeOverlay.js`):

- Fetches **IntroDB** `GET https://api.introdb.app/segments?imdb_id=<tt>&season=<n>&episode=<n>`
  for series, and `?imdb_id=<tt>&is_movie=true` for movies. No API key.
- Fallback sources: **AniSkip** `GET https://api.aniskip.com/v2/skip-times/<malId>/<episode>?types[]=op&types[]=ed&types[]=recap&types[]=mixed-op&types[]=mixed-ed&episodeLength=0`
  and Anime-Skip GraphQL (needs a user client id, not suitable as default). Container
  chapters also map to intervals (`Opening`, `Ending`, `Credits`, `Recap`, `Intro`).
- Segment types: `intro`, `recap`, `outro`, `movie-credits`, `post-credits`, plus anime
  aliases `op`, `ed`, `mixed-op`, `mixed-ed`.
- Priority merge: IntroDB first, then AniSkip, then Anime-Skip; duplicate categories dedupe.
- Cache: 30 min for non-empty results, 2 min for empty, 200 entries, in-memory.
- Playback: every 250 ms find the active interval at the current position. Show a skip button
  with a countdown/progress; dismiss hides it for that interval; a seek-suppression window
  hides it while the TV reports the pre-seek position. Hide it at the intro end automatically.
- The skip button is hidden while controls are hidden unless raised with controls; the
  auto-hide timer can hide it until controls reopen. Label depends on type (`Skip intro`,
  `Skip recap`, `Skip outro` / `Skip credits`; if a post-credits scene follows, jump to that
  scene rather than past it).
- Next episode: a card appears near the end. The JS app has settings `autoPlayNextEpisodeEnabled`,
  percentage/minutes-before-end thresholds, "still watching" after N auto-plays, and marks the
  content end from outro/movie-credits markers. Next episode is resolved from the current
  season's episode list (plus next season), and only shown if it has aired.

## 2. Live provider check (native Rust path)

Tested directly from WSL with curl on 30 Dec 2026:

- `GET https://api.introdb.app/segments?imdb_id=tt0903747&season=1&episode=1`
  returned `{"imdb_id":"tt0903747","media_type":"tv","season":1,"episode":1,
  "intro":null,"recap":null,"outro":{"start_sec":3431,"end_sec":3500,...},
  "post_credits":null,"no_intro":true,"no_recap":true,"no_outro":false}`.
- `GET https://api.introdb.app/segments?imdb_id=tt1160419&is_movie=true`
  returned all segment fields `null` with `no_*` flags (no marker for that film yet).
- `GET https://api.aniskip.com/v2/skip-times/1/1?types[]=op&types[]=ed&episodeLength=0`
  returned `found:true` with `results[].skipType` (`op`/`ed`) and
  `interval.startTime/endTime` in seconds.

IntroDB response shape (authoritative for the client):
`intro`, `recap`, `outro`, `post_credits`, each either `null` or
`{ start_sec, end_sec, start_ms, end_ms, confidence, submission_count, updated_at }`,
plus `no_intro`, `no_recap`, `no_outro` booleans. Mapping rules the JS app uses:

- Series: `intro`→intro, `recap`→recap, `outro`→outro.
- Movie: `outro`→`movie-credits`; `post_credits`→post-credits; if the post-credits scene
  overlaps the credits, truncate credits at the scene start.
- Discard intervals with `end <= start`, negative start, or non-finite values.
- Post-credits target: if an `outro`/`movie-credits` is followed by a `post-credits` scene,
  the skip action jumps to the start of the post-credits scene (so the scene is not skipped).

No API key or account is required for IntroDB/AniSkip. IntroDB needs the IMDb id
(`tt...`), season and episode (episode metadata already comes from Cinemeta on every detail
and episode selection). Anime ids require resolving MAL/AniList ids (the JS app has
`animeIdResolver`, likely Simkl/AniList; this is extra work and can be deferred; IntroDB
already covers many anime).

## 3. What the native app has today

- `crates/data` already parses Cinemeta `Meta.videos` including `id`, `season`, `episode`,
  `name`, `released`; `app/src/torbox_ui.rs` builds `seasons`/episodes via `build_seasons`
  and has `season_index_of`, `selected_video_index`, and `open_detail`/`play_stream`.
- Playback is `app/src/s2.rs::play_in_window` → `crates/play-uri` URI session. It owns
  `ControlState`: reported position, duration, parsed audio/subtitle tracks, buffer, video
  stats, pause/seek controls. `play_in_window` polls every 10 ms and renders the v4 overlay
  from `app/src/controls.rs` + `app/src/lamplight.rs::draw_controls`.
- `PlayRequest`/`NowPlaying` currently carry title, facts, duration, HDR, resume position,
  source facts, link host/format. There is **no content id (IMDb), season, episode,
  episode label id, or next-episode context** in the playback request yet.
- `playback_finished` records history and returns to Detail; there is no automatic next
  episode and no post-play card. `history.rs` tracks per-episode progress and finished state.
- The playback overlay already has: hidden / controls / paused-rest, loading, skip chip,
  stats short/full, audio/subtitle pickers, seek gestures, Back twice to stop, and a 600 ms
  Back guard. All drawing is `Painter` primitives over the hardware video plane; overlay
  frames are transparent outside the drawn elements and run the straight-alpha pass.

## 4. Proposed native data path

1. New `crates/data` module `skip.rs` or `introdb.rs`:
   - `SkipSegment { start_ms, end_ms, kind }`, `SkipKind { Intro, Recap, Outro, Credits,
     PostCredits }`.
   - `fetch_skip_segments(http, imdb_id, season, episode, is_movie) -> Result<Vec<SkipSegment>, …>`
     parsing IntroDB JSON (serde derive; tolerant of missing fields) with the JS mapping
     rules above; 3–5 s timeout; cache via `CachedHttp` (long TTL, e.g. 24 h for non-empty,
     30 min for empty; bounded memory/disk already exists).
   - Optional AniSkip fallback only if MAL id resolution exists; skip Anime-Skip GraphQL
     (needs a user client id setting). Container chapters are not exposed by the webOS URI
     pipeline (needs checking; likely not available), so treat as future work.
2. Extend `NowPlaying` (and the request construction in `torbox_ui.rs`) with:
   - `content_id: Option<String>` (IMDb `tt...`), `season: Option<u32>`, `episode: Option<u32>`,
     `is_movie: bool`, and `next_episode: Option<NextEpisodeInfo>` where
     `NextEpisodeInfo { video_id, season, episode, title, episode_label, still_url,
     runtime_ms }`.
   - Resolve next episode from the same `Meta.videos`/`seasons` data already loaded on
     Detail: next episode in the season; if none, first episode of the next season; skip
     unreleased/out-of-order entries using `released` date (reuse `video_is_out`).
3. Player integration (`s2.rs` / `controls.rs`):
   - Request skip segments asynchronously as soon as playback starts (worker thread; do not
     block starting video). When they arrive, merge and drive the skip prompt.
   - Poll position from `ControlState.reported_position_ms`; expose `skip: Option<SkipPrompt>`
     and `next: Option<NextCard>` in `ControlsView`, with the current seek request route.
   - Skip action: `session.request_seek(target_ms)`; suppress the prompt for the interval
     (and a short seek-settle guard) so a stale pre-seek position does not re-show it.
   - Next episode action: end current `play_in_window` with a `PlayCompletion::NextEpisode`
     outcome (or queue a `PlayRequest` for the next episode resolved through the existing
     Detail stream lookup: open next video id / use same source/addon path), or auto-advance
     on user OK only for the first slice (no countdown default unless designed).
   - No network on the overlay draw path. All state is small fixed fields; no new deps.

## 5. Edge cases / policy questions

- No markers: no prompt at all; do not invent intro/outro ranges. Movies may have
  `movie-credits`/post-credits; series may have `intro`/`recap`/`outro`.
- Resume after skipping intro/outro: history progress uses real position; skipping outro
  should mark episode finished when next episode is chosen (existing history finish rules).
- Post-credits: skip outro jumps to the post-credits scene start, then prompt to advance
  after the scene/credits end. Show next-episode card near content end.
- Provider latency: never delay Play; show the skip prompt only once data is available.
- Cache: reuse `app/src/cache.rs` two-tier cache with a dedicated TTL; keep memory tiny.
- Settings: reuse the existing `skip_intro_enabled` concept as a setting once the feature
  ships (default on); maybe "Auto-play next episode" default off for v1 (suggested card,
  explicit OK).
- Reduced motion/OLED: prompts are static chips plus the same fade tokens as V4 controls;
  no looping animations beyond the existing countdown if any.
- HDR: overlay drawing goes through existing `output_gain(0.75)`/fade rules.

## 6. Design (Opus)

Design brief and mockups: `docs/SKIP-INTRO-DESIGN.md` + `docs/mockups/skip-*` (separate
Opus design pass, 30 Dec 2026). The Rust implementation should follow the chosen geometry
and keep the data path above.
