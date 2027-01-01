//! Built-in icon assets (SVG sources in `assets/icons/`). The sources are pre-rendered at 224 px
//! into alpha-mask PNGs under `assets/icons/png/` (by `nuvio_gfx`'s `gen_icons` example, built with
//! `--features svg-raster`); the app embeds the PNG masks via `include_bytes!`, so the television
//! binary carries no SVG parser. Each icon lives as a source file under
//! assets/icons/ (authored as a white #ffffff mask), embedded once. On first use
//! at a given pixel size we decode the mask, area-filter it to the draw size, upload it once as a
//! GL texture (cached), and draw it through the Painter with a per-state tint. Main/GL-thread only.
//!
//! ## Authoring contract (what an asset may contain)
//!
//! The result is a **mask**: only alpha survives, so gradients and multi-colour fills are wasted
//! and the tint is the whole colour story. Beyond that, two rules that are not obvious until a
//! mark looks wrong on the panel — both verified by rasterizing through `src/svg.c` itself:
//!
//! 1. **A mark is ONE `<path>`; a composite mark is that path's overlapping SUBPATHS.** Subpaths
//!    of one path are winding-unioned by the rasterizer, so the joins carry no seam. Separate
//!    `<circle>`/`<path>` ELEMENTS are alpha-composited instead — `a1 + a2(1-a1)` — so wherever
//!    two antialiased edges run together the union lands at ~0.75 alpha and the mark wears a
//!    visible crease. The pre-redraw `popcorn-spilled.svg` did exactly that (140/255 at 34px,
//!    16/255 at 136px — a composite seam gets WORSE with resolution, which is how it tells itself
//!    apart from a real notch).
//! 2. **Every subpath winds the same way** (these are all clockwise). Nonzero fill turns a
//!    counter-clockwise subpath into a HOLE punched through whatever it overlaps, which looks
//!    like a rasterizer bug and is not one.
//!
//! Grade a new mark by rasterizing it at its real draw size and at 4×: full opacity reached, no
//! sub-255 pixel more than 2px inside the ink except where the geometry really is notched (it
//! resolves to a clean gap at 4×), and no ink on the border.
#![allow(dead_code)]
use crate::{Painter, Rect};
use std::cell::RefCell;
use std::os::raw::c_uint;

// `Debug` so a host test can name the glyph it expected: `widgets`' play-indicator table grades
// an Option<Icon> per cell and an assertion that cannot print the two sides is one nobody reads.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Icon {
    /// Two people joined by one agreement line. A one-colour stroked mask that NanoSVG can
    /// rasterize at icon and artwork sizes without unsupported filters.
    Agreement,
    Cc,
    Audio,
    Check,
    Chevron, // points RIGHT; the directional variants below are separate masks (the
    // rasterizer draws untransformed, so direction is per-asset, not a rotation)
    ChevronDown,
    ChevronUp,
    /// Points LEFT — the route crumb's mark, and the mirror of [`Icon::Chevron`] rather than a
    /// second drawing: same viewBox, same stroke, the path reflected about x=12, so the two share
    /// one [`ink_x`] entry and a row's drill-in chevron and a crumb's return chevron are visibly
    /// the same object pointing two ways.
    ChevronLeft,
    /// The watch-state ACTIONS, as **filled** discs: a check knocked out of one for "Mark as
    /// Watched", a minus knocked out of one for "Mark as Unwatched" (`screens::item_menu::state_rows`).
    /// Filled is the rule, not a preference: it is what stops an ACTION being read as a STATE. The
    /// leading column carries a picker's bare tick or an action's glyph and nothing else — a switch
    /// states itself as a word at the row's trailing edge (`Row::toggle`), so a hollow circle here
    /// would be a third grammar for the same column. (There was one, briefly, on 2026-08-13: a
    /// ring/ticked-ring pair. The design system deleted both assets the same evening.)
    ///
    /// Both are one `<path>` with **`fill-rule="evenodd"`**, which is how the mark is knocked out of
    /// the disc — the one place this set departs from the all-subpaths-wind-the-same-way rule above,
    /// and it is load-bearing: under nonzero the knockout fills solid and the mark disappears.
    /// Verified through `src/svg.c` itself at 26px and 4×, where the gap resolves clean.
    CheckCircleFill,
    /// See [`Icon::CheckCircleFill`].
    MinusCircleFill,
    /// A bare horizontal stroke — the "remove" half of the bare [`Icon::Check`], for a control that
    /// is ALREADY a circle (a hero or detail disc button), where a filled disc inside a disc would
    /// be two circles saying one thing. Its user is the detail hero's *mark unwatched* disc, beside
    /// a `Check` on the same ground: the pair `detail::hero_ctls` draws for a part-watched item.
    Minus,
    /// The player row's Previous/Next episode discs.
    Previous,
    Next,
    Play,
    Pause,
    /// The transport pair — two filled triangles, pointing back and forward. Worn by ONE surface:
    /// the player HUD's transport state read-out beside the elapsed clock
    /// (`player_hud::render`, via `plx_appkit::player_hud::transport_mark`), where
    /// `Rewind` marks the playhead travelling
    /// BACKWARDS and `FastForward` marks it travelling forwards — a scrub, a chapter/marker hop and
    /// a rapid-seek burst alike. They are a read-out, never a control: there is no rewind BUTTON in
    /// this app and the design system forbids adding one.
    ///
    /// **Both live in [`Icon::Pause`]'s own 14-unit band** (y 5..19 of a 24 viewBox), which is the
    /// design system's transport rule rather than a coincidence — the read-out is one small slot
    /// that swaps glyphs under a running clock, and a family drawn to a common band does not shift
    /// optical weight when the state flips. Do not rescale either mark to "fill the box".
    ///
    /// Two `<path>` ELEMENTS rather than one path's subpaths, which the module doc's rule 1 would
    /// normally forbid — permitted for exactly [`Icon::Crowd`]'s reason: the triangles do not touch
    /// (0.8 units apart), so there is no join for the alpha composite to crease along.
    Rewind,
    /// See [`Icon::Rewind`].
    FastForward,
    SkipBack,
    SkipForward,
    /// Counter-clockwise circular arrow (↺) — **the detail hero's restart disc, and only that**.
    ///
    /// It is the same ACTION as [`Icon::PlayStart`], which is normally how a second mark gets
    /// deleted, and this one was — on 2026-08-21, on exactly that reasoning. It came back the next
    /// day because the argument had the wrong scope. Cross-surface consistency is worth having,
    /// but it loses to DISCRIMINABILITY WITHIN A ROW, and the hero is the only place these two
    /// facts collide: the disc sits ~20px from the Play/Resume pill, it is icon-ONLY at rest (the
    /// verb is behind the unfurl, so it exists for a fraction of a second on focus and never for
    /// the control beside it), and `play-start` is a play triangle with a bar — at three metres,
    /// the pill's ▶ with a tick of extra ink. Two controls that start playback, distinguished by
    /// a 3px stem.
    ///
    /// The menu ROW has neither problem: its glyph is 20px from the words *Play from Start*, and
    /// nothing beside it is a play triangle. So the row keeps `PlayStart` and the disc takes this,
    /// and the divergence is the point rather than drift — see [`Icon::PlayStart`].
    Restart,
    /// A play triangle knocked out of a landscape frame — the detail hero's Trailer disc and
    /// the item menu's Play Trailer row. One path, evenodd knockout, same construction as
    /// [`Icon::CheckCircleFill`].
    Trailer,
    Info,
    /// Warning triangle — `info.svg`'s sibling (same 24 viewBox, 2.2 stroke, round caps/joins,
    /// dot-and-bar inverted). From `Plex Pass Awareness.dc.html`: the facts row's HDR chip at
    /// ~24px and the playback-failed read-out at 96px. Outline, not filled — a solid triangle
    /// reads as an error state where this marks a warning or a verdict already worded in text.
    Alert,
    User,
    Group,
    Backspace,
    /// A screen with a play triangle — the item menu's "Go to Episode" leading glyph.
    Episode,
    /// A stack of layers — the item menu's "Go to Show" leading glyph (a series of episodes).
    Show,
    /// A portrait card with a second one behind it — a COLLECTION, drawn by the neutral tile of a
    /// collection that has no artwork of its own (`ui::collection_tile`). Two stroked elements
    /// that never touch (a unit of air between them), so rule 1's crease cannot form.
    Collection,
    /// A play triangle behind a leading bar — **"Play from Start"** (restart, not resume), worn by
    /// the card menu's row of that name and by nothing else.
    ///
    /// It is the better mark of the two, and that is why it has the surface where a mark is only
    /// reinforcement: it says *from the beginning*, where [`Icon::Restart`]'s `↺` says *again*,
    /// which is a different promise from the one the press keeps. What it cannot do is be the sole
    /// carrier of "this is not the Play button" while standing next to the Play button — a
    /// triangle-plus-bar against a triangle, both icon-only, at three metres. That is the hero
    /// disc's whole job, so the hero takes `Restart` instead.
    ///
    /// **The two are one action deliberately drawn twice, and the split is by SURFACE, not by
    /// accident**: wherever the verb is written out beside the glyph, this is the mark. Read
    /// [`Icon::Restart`] before reconciling them — they were reconciled once, on 2026-08-21, and it
    /// was wrong.
    PlayStart,
    /// An X — "remove this" (the item menu's Remove from Continue Watching row).
    Close,
    Star,
    /// A horizontal ellipsis — "more options". The player transport's third control disc, which
    /// opens the overflow popover (`appkit/more_menu.rs`). Overflow, so it sits at the END of the row.
    More,
    /// The magnifier — the only pill in the shared top strip that is a MARK instead of a word
    /// (`ui_kits/tv-app/SearchScreen.jsx`). Drawn at 1.15× the strip's own type rung, inked exactly as a
    /// label would be, so it reads as one of the row rather than as an ornament on it.
    ///
    /// ONE `<path>`, two subpaths (the ring as a pair of half-arcs, then the handle), both STROKED
    /// — `info.svg`'s construction, and the reason it is one element rather than a `<circle>` plus
    /// a `<line>`: separate elements alpha-composite, and where the handle meets the ring their two
    /// antialiased edges would land at ~0.75 and wear a visible crease (see the module doc). The
    /// handle also starts just outside the ring, so the round caps close the joint without the two
    /// strokes overlapping at all.
    Search,
    // ---- review-score marks (the detail hero's ratings row) ----
    //
    // These are OUR OWN drawings, not reproductions. Rotten Tomatoes' marks — the fruit, the
    // Certified Fresh seal, the popcorn tub — were shipped here until 2026-08-02 and removed:
    // RT offers no public licence (it reviews each use case by case and forbids altering its
    // score logos without written permission; docs/distribution.md §11), and redrawing a mark is
    // the standard infringement pattern rather than a defence. The provider is now NAMED in text
    // instead, which is referential use and needs no licence — so the glyph no longer has to say
    // *whose* score this is. It only has to carry the VERDICT, which is what these four do.
    //
    // Two layers per mark for the same reason as before: the rasterizer renders a MASK and the
    // colour is the tint (`theme::RATING_*`), so a two-tone mark needs two masks at one rect.
    // Both critic layers share one 26×26 viewBox and register exactly.
    /// The tomato's body. Tinted [`theme::RATING_FRESH`] for a ripe score and
    /// [`theme::RATING_CERTIFIED`] for the rarer Certified bar — the SAME fruit struck in gold,
    /// not a seal, which is the one substantive simplification against the retired art.
    Tomato,
    /// The stem-and-sepals over [`Icon::Tomato`]. Painted [`theme::RATING_LEAF`] on a fresh or
    /// certified body and [`theme::RATING_MUTED`] on a hollow one. Its base sits INSIDE the body's
    /// silhouette, so the two masks overlap solidly instead of meeting at a seam.
    TomatoCalyx,
    /// A rotten score: the same fruit drained to an outline. A stroked ring rather than a splat —
    /// the negation is "the colour has gone out of it", which needs no second device.
    TomatoHollow,
    /// The audience mark: a CROWD — two figures under one shoulder line, so it reads as "many
    /// people" rather than "a person". One layer, and the only mark here with four elements in it:
    /// permitted because none of them touch (heads clear their bodies by ~2.5 units and the two
    /// figures do not overlap in x), so there is no antialiased seam for them to composite across.
    /// It negates by DRAINING to [`theme::RATING_MUTED`] rather than going hollow: a single fruit
    /// can carry an outline, but outlining every shape in a crowd is a tangle of strokes at 30px.
    Crowd,
    // ---- read-out glyphs (the 112px mark `StatusOverlay::page` draws above a page-filling
    // `Failed` verdict — spec "1A") ----
    //
    // Twelve marks, one family: a BASE says what is involved (a server, plex.tv, an account, a
    // sign-in's stored key, a profile roster, a wait's clock), a BADGE knocked out of it says what
    // went wrong (a plus/minus/x/question/alert), and `telemetry::incident::IncidentContext::
    // readout_glyph` is the ONE place that reads an `IncidentKind` and picks which. `WifiSlash`
    // stands alone — there is no server to blame when the TV itself has no link. Drawn by
    // `tools/readout-glyphs.py` (`shapely` polygon booleans, not hand-authored paths) because the
    // badge's knockout is `fill-rule="evenodd"` — see [`Icon::CheckCircleFill`]'s doc for why that
    // is the one place this module's "every subpath winds the same way" rule does not hold — and a
    // hand-drawn badge-on-base composite would recreate exactly the seam that doc warns about.
    /// A clock, alert badge — a wait that ran out (`IncidentKind::PinExpired`/`LinkStalled`).
    ClockBadgeAlert,
    /// A cloud, alert badge — plex.tv answered but with an error, or the app's own machinery
    /// failed (an `Internal` cause, the closest honest read among these twelve).
    CloudBadgeAlert,
    /// A globe, minus badge — plex.tv did not answer and the failure is not DNS or TLS.
    GlobeBadgeMinus,
    /// A globe, question badge — plex.tv could not be found (DNS).
    GlobeBadgeQuestion,
    /// A key, alert badge — the sign-in could not be saved or read back
    /// (`IncidentKind::SaveFailed`/`StoredLocked`).
    KeyBadgeAlert,
    /// A lock, alert badge — plex.tv could not be reached securely (TLS).
    LockBadgeAlert,
    /// Two people, alert badge — a profile switch failed (`IncidentKind::ProfileSwitch`).
    PeopleBadgeAlert,
    /// One person, X badge — plex.tv refused the account token (`IncidentKind::Authorization`).
    PersonBadgeXmark,
    /// A server, minus badge — a known server did not answer (Home's and the Library's own
    /// "can't reach" verdict, and `Discovery(Silent)` targeting `Servers`).
    ServerBadgeMinus,
    /// A server, plus badge — the account has no server at all (`DiscoveryClass::NoServers`).
    ServerBadgePlus,
    /// A server, X badge — a server answered and refused (`DiscoveryClass::Refused`).
    ServerBadgeXmark,
    /// A crossed-out wifi arc — no internet to even reach plex.tv (`IncidentKind::PinCreate`).
    WifiSlash,
    // ---- Watchlist marks (docs/watchlist-plan.md, DS1) ----
    //
    // Baked by `tools/readout-glyphs.py`'s INLINE table at the inline 2.2 weight (search, restart,
    // info), one even-odd path each, so they sit beside the stroked family without a weight step.
    /// A bookmark ribbon, outline — the Watchlist's not-on-the-list mark.
    Bookmark,
    /// The same silhouette filled, so the outline-to-filled state flip never moves an edge.
    BookmarkFill,
    /// A plain clock face — the Watchlist's coming-soon mark (the read-out's clock base, inline weight).
    Clock,
    /// A server with a slash through it — the Watchlist's server-offline mark (the read-out's server
    /// base, slashed the way [`Icon::WifiSlash`] is).
    ServerSlash,
    /// A ring with a bar through it — the Watchlist's on-no-server mark, the universal "unavailable"
    /// sign at the inline weight.
    CircleSlash,
    /// Three centred bars, long to short — the sort mark. Worn by
    /// the Library header's sort control, where it leads the chosen criterion
    /// ("= Date added v"); it says "ordered by", not "filter". The Design System's own `sort.svg`
    /// byte for byte (`M4 7L20 7M7 12L17 12M10 17L14 17`, stroke 2.2, round caps), so it has no third-party entry.
    Sort,
    /// Permanent deletion, distinct from the reversible Remove actions' X.
    Trash,
}

/// **Where a mark's INK sits inside its 24-unit viewBox**, as `(left, right)` fractions — and
/// [`band`] below, the vertical half of the same question.
///
/// Here rather than in the screens because it is a property of the ASSET. Two screens had already
/// transcribed it independently and in two different shapes — `player_hud`'s transport slot carried
/// an `(l, r)` tuple per glyph so the gap after the elapsed clock is measured to ink rather than to
/// box, and `home`'s hero pager carried a single leading bearing for `chevron.svg` — with nothing in
/// either file pointing back at the `.svg` whose numbers they are. `assets/icons/*.svg` is exactly
/// the kind of file that gets re-drawn (this module's own doc invites it), and a re-draw moved both
/// of those silently: no compile error, no test.
///
/// Default `(0.0, 1.0)` is "ink fills the box", which is what an unmeasured mark is assumed to do
/// and what every caller wanted before any of this existed.
pub const fn ink_x(id: Icon) -> (f32, f32) {
    match id {
        Icon::Pause => (7.0 / 24.0, 17.0 / 24.0),
        Icon::Play => (6.0 / 24.0, 20.0 / 24.0),
        Icon::Rewind | Icon::FastForward => (2.6 / 24.0, 21.4 / 24.0),
        // One entry for the mirrored pair: the reflected path has the same ink bounds.
        Icon::Chevron | Icon::ChevronLeft => (7.5 / 24.0, 16.5 / 24.0),
        // The fold pair: path x 6..18 plus the 3-unit stroke's 1.5 each side. One entry, the pair
        // reflected about y=12 (`the_fold_chevrons_ink_matches_their_assets`).
        Icon::ChevronDown | Icon::ChevronUp => (4.5 / 24.0, 19.5 / 24.0),
        // The bookmark pair share one silhouette, so one entry (the fill is the outline's own shape).
        Icon::Bookmark | Icon::BookmarkFill => (4.4 / 24.0, 19.6 / 24.0),
        Icon::Clock | Icon::ServerSlash | Icon::CircleSlash => (1.9 / 24.0, 22.1 / 24.0),
        // The sort bars: path x 4..20 plus the 2.2-unit stroke's 1.1 each side.
        Icon::Sort => (2.9 / 24.0, 21.1 / 24.0),
        Icon::Trash => (3.0 / 24.0, 21.0 / 24.0),
        _ => (0.0, 1.0),
    }
}

/// A mark's ink HEIGHT as a fraction of its viewBox. The transport family — rewind, pause,
/// fast-forward — is authored to one 14-unit band precisely so a small player HUD never shifts
/// weight when the state flips, and `play.svg` is the one member that is NOT: it spans y=4..20, so
/// 16 units, because it predates that slot and is worn elsewhere at its own size. A caller drawing
/// the family in one slot scales by `band(Pause) / band(id)` and the odd one out stops being the
/// player HUD's private problem.
pub const fn band(id: Icon) -> f32 {
    match id {
        Icon::Pause | Icon::Rewind | Icon::FastForward => 14.0 / 24.0,
        Icon::Play => 16.0 / 24.0,
        // Measured ink heights of the Watchlist marks (y 1.9..21.4, 1.9..22.1, 1.5..22.5).
        Icon::Bookmark | Icon::BookmarkFill => 19.5 / 24.0,
        Icon::Clock | Icon::CircleSlash => 20.2 / 24.0,
        Icon::ServerSlash => 21.0 / 24.0,
        Icon::Trash => 19.5 / 24.0,
        _ => 1.0,
    }
}

/// How far a review-score mark is drawn PAST the box its caller gives it, about the box's centre, so
/// the mark's body fills the box the way the Library board draws it. The tomato's body is a disc of
/// 15.2 units in a 26-unit viewBox (58% of the box: the viewBox leaves room for the stem above it),
/// where the board's disc is 15 px in a 20 px box (75%): a tomato handed a 20 px box is enlarged by
/// 0.75 / 0.585 so its body is the board's 15 px, the stem rising past the box. The art itself is
/// unchanged; every layer of one mark takes the same zoom (they share a viewBox and register).
/// 1.0 for every other glyph.
pub const fn mark_zoom(id: Icon) -> f32 {
    match id {
        Icon::Tomato | Icon::TomatoCalyx | Icon::TomatoHollow => (15.0 / 20.0) / (15.2 / 26.0),
        _ => 1.0,
    }
}

fn src_png(id: Icon) -> &'static [u8] {
    match id {
        Icon::Agreement => include_bytes!("../../../assets/icons/png/agreement.png"),
        Icon::Cc => include_bytes!("../../../assets/icons/png/cc.png"),
        Icon::Audio => include_bytes!("../../../assets/icons/png/audio.png"),
        Icon::Check => include_bytes!("../../../assets/icons/png/check.png"),
        Icon::Chevron => include_bytes!("../../../assets/icons/png/chevron.png"),
        Icon::ChevronLeft => include_bytes!("../../../assets/icons/png/chevron-left.png"),
        Icon::ChevronDown => include_bytes!("../../../assets/icons/png/chevron-down.png"),
        Icon::ChevronUp => include_bytes!("../../../assets/icons/png/chevron-up.png"),
        Icon::CheckCircleFill => include_bytes!("../../../assets/icons/png/check-circle-fill.png"),
        Icon::MinusCircleFill => include_bytes!("../../../assets/icons/png/minus-circle-fill.png"),
        Icon::Minus => include_bytes!("../../../assets/icons/png/minus.png"),
        Icon::Play => include_bytes!("../../../assets/icons/png/play.png"),
        Icon::Pause => include_bytes!("../../../assets/icons/png/pause.png"),
        Icon::Rewind => include_bytes!("../../../assets/icons/png/rewind.png"),
        Icon::FastForward => include_bytes!("../../../assets/icons/png/fast-forward.png"),
        Icon::SkipBack => include_bytes!("../../../assets/icons/png/skip-back.png"),
        Icon::SkipForward => include_bytes!("../../../assets/icons/png/skip-forward.png"),
        Icon::Restart => include_bytes!("../../../assets/icons/png/restart.png"),
        Icon::Trailer => include_bytes!("../../../assets/icons/png/trailer.png"),
        Icon::Info => include_bytes!("../../../assets/icons/png/info.png"),
        Icon::Alert => include_bytes!("../../../assets/icons/png/alert.png"),
        Icon::User => include_bytes!("../../../assets/icons/png/user.png"),
        Icon::Group => include_bytes!("../../../assets/icons/png/group.png"),
        Icon::Backspace => include_bytes!("../../../assets/icons/png/backspace.png"),
        Icon::Episode => include_bytes!("../../../assets/icons/png/episode.png"),
        Icon::Show => include_bytes!("../../../assets/icons/png/show.png"),
        Icon::Collection => include_bytes!("../../../assets/icons/png/collection.png"),
        Icon::Previous => include_bytes!("../../../assets/icons/png/previous.png"),
        Icon::Next => include_bytes!("../../../assets/icons/png/next.png"),
        Icon::PlayStart => include_bytes!("../../../assets/icons/png/play-start.png"),
        Icon::Close => include_bytes!("../../../assets/icons/png/close.png"),
        Icon::Star => include_bytes!("../../../assets/icons/png/star.png"),
        Icon::Trash => include_bytes!("../../../assets/icons/png/trash.png"),
        Icon::More => include_bytes!("../../../assets/icons/png/more.png"),
        Icon::Search => include_bytes!("../../../assets/icons/png/search.png"),
        Icon::Tomato => include_bytes!("../../../assets/icons/png/tomato.png"),
        Icon::TomatoCalyx => include_bytes!("../../../assets/icons/png/tomato-calyx.png"),
        Icon::TomatoHollow => include_bytes!("../../../assets/icons/png/tomato-hollow.png"),
        Icon::Crowd => include_bytes!("../../../assets/icons/png/crowd.png"),
        Icon::ClockBadgeAlert => include_bytes!("../../../assets/icons/png/clock-badge-alert.png"),
        Icon::CloudBadgeAlert => include_bytes!("../../../assets/icons/png/cloud-badge-alert.png"),
        Icon::GlobeBadgeMinus => include_bytes!("../../../assets/icons/png/globe-badge-minus.png"),
        Icon::GlobeBadgeQuestion => {
            include_bytes!("../../../assets/icons/png/globe-badge-question.png")
        }
        Icon::KeyBadgeAlert => include_bytes!("../../../assets/icons/png/key-badge-alert.png"),
        Icon::LockBadgeAlert => include_bytes!("../../../assets/icons/png/lock-badge-alert.png"),
        Icon::PeopleBadgeAlert => {
            include_bytes!("../../../assets/icons/png/people-badge-alert.png")
        }
        Icon::PersonBadgeXmark => {
            include_bytes!("../../../assets/icons/png/person-badge-xmark.png")
        }
        Icon::ServerBadgeMinus => {
            include_bytes!("../../../assets/icons/png/server-badge-minus.png")
        }
        Icon::ServerBadgePlus => include_bytes!("../../../assets/icons/png/server-badge-plus.png"),
        Icon::ServerBadgeXmark => {
            include_bytes!("../../../assets/icons/png/server-badge-xmark.png")
        }
        Icon::WifiSlash => include_bytes!("../../../assets/icons/png/wifi-slash.png"),
        Icon::Bookmark => include_bytes!("../../../assets/icons/png/bookmark.png"),
        Icon::BookmarkFill => include_bytes!("../../../assets/icons/png/bookmark-fill.png"),
        Icon::Clock => include_bytes!("../../../assets/icons/png/clock.png"),
        Icon::ServerSlash => include_bytes!("../../../assets/icons/png/server-slash.png"),
        Icon::CircleSlash => include_bytes!("../../../assets/icons/png/circle-slash.png"),
        Icon::Sort => include_bytes!("../../../assets/icons/png/sort.png"),
    }
}

#[cfg(test)]
fn src(id: Icon) -> &'static str {
    match id {
        Icon::Agreement => include_str!("../../../assets/icons/agreement.svg"),
        Icon::Cc => include_str!("../../../assets/icons/cc.svg"),
        Icon::Audio => include_str!("../../../assets/icons/audio.svg"),
        Icon::Check => include_str!("../../../assets/icons/check.svg"),
        Icon::Chevron => include_str!("../../../assets/icons/chevron.svg"),
        Icon::ChevronLeft => include_str!("../../../assets/icons/chevron-left.svg"),
        Icon::ChevronDown => include_str!("../../../assets/icons/chevron-down.svg"),
        Icon::ChevronUp => include_str!("../../../assets/icons/chevron-up.svg"),
        Icon::CheckCircleFill => include_str!("../../../assets/icons/check-circle-fill.svg"),
        Icon::MinusCircleFill => include_str!("../../../assets/icons/minus-circle-fill.svg"),
        Icon::Minus => include_str!("../../../assets/icons/minus.svg"),
        Icon::Play => include_str!("../../../assets/icons/play.svg"),
        Icon::Pause => include_str!("../../../assets/icons/pause.svg"),
        Icon::Rewind => include_str!("../../../assets/icons/rewind.svg"),
        Icon::FastForward => include_str!("../../../assets/icons/fast-forward.svg"),
        Icon::SkipBack => include_str!("../../../assets/icons/skip-back.svg"),
        Icon::SkipForward => include_str!("../../../assets/icons/skip-forward.svg"),
        Icon::Restart => include_str!("../../../assets/icons/restart.svg"),
        Icon::Trailer => include_str!("../../../assets/icons/trailer.svg"),
        Icon::Info => include_str!("../../../assets/icons/info.svg"),
        Icon::Alert => include_str!("../../../assets/icons/alert.svg"),
        Icon::User => include_str!("../../../assets/icons/user.svg"),
        Icon::Group => include_str!("../../../assets/icons/group.svg"),
        Icon::Backspace => include_str!("../../../assets/icons/backspace.svg"),
        Icon::Episode => include_str!("../../../assets/icons/episode.svg"),
        Icon::Show => include_str!("../../../assets/icons/show.svg"),
        Icon::Collection => include_str!("../../../assets/icons/collection.svg"),
        Icon::Previous => include_str!("../../../assets/icons/previous.svg"),
        Icon::Next => include_str!("../../../assets/icons/next.svg"),
        Icon::PlayStart => include_str!("../../../assets/icons/play-start.svg"),
        Icon::Close => include_str!("../../../assets/icons/close.svg"),
        Icon::Star => include_str!("../../../assets/icons/star.svg"),
        Icon::Trash => include_str!("../../../assets/icons/trash.svg"),
        Icon::More => include_str!("../../../assets/icons/more.svg"),
        Icon::Search => include_str!("../../../assets/icons/search.svg"),
        Icon::Tomato => include_str!("../../../assets/icons/tomato.svg"),
        Icon::TomatoCalyx => include_str!("../../../assets/icons/tomato-calyx.svg"),
        Icon::TomatoHollow => include_str!("../../../assets/icons/tomato-hollow.svg"),
        Icon::Crowd => include_str!("../../../assets/icons/crowd.svg"),
        Icon::ClockBadgeAlert => include_str!("../../../assets/icons/clock-badge-alert.svg"),
        Icon::CloudBadgeAlert => include_str!("../../../assets/icons/cloud-badge-alert.svg"),
        Icon::GlobeBadgeMinus => include_str!("../../../assets/icons/globe-badge-minus.svg"),
        Icon::GlobeBadgeQuestion => include_str!("../../../assets/icons/globe-badge-question.svg"),
        Icon::KeyBadgeAlert => include_str!("../../../assets/icons/key-badge-alert.svg"),
        Icon::LockBadgeAlert => include_str!("../../../assets/icons/lock-badge-alert.svg"),
        Icon::PeopleBadgeAlert => include_str!("../../../assets/icons/people-badge-alert.svg"),
        Icon::PersonBadgeXmark => include_str!("../../../assets/icons/person-badge-xmark.svg"),
        Icon::ServerBadgeMinus => include_str!("../../../assets/icons/server-badge-minus.svg"),
        Icon::ServerBadgePlus => include_str!("../../../assets/icons/server-badge-plus.svg"),
        Icon::ServerBadgeXmark => include_str!("../../../assets/icons/server-badge-xmark.svg"),
        Icon::WifiSlash => include_str!("../../../assets/icons/wifi-slash.svg"),
        Icon::Bookmark => include_str!("../../../assets/icons/bookmark.svg"),
        Icon::BookmarkFill => include_str!("../../../assets/icons/bookmark-fill.svg"),
        Icon::Clock => include_str!("../../../assets/icons/clock.svg"),
        Icon::ServerSlash => include_str!("../../../assets/icons/server-slash.svg"),
        Icon::CircleSlash => include_str!("../../../assets/icons/circle-slash.svg"),
        Icon::Sort => include_str!("../../../assets/icons/sort.svg"),
    }
}

// (icon, px) → GL texture. The UI is fixed 1080p so only a handful of (icon,size) pairs ever
// appear; a flat Vec is plenty. Rasterize+upload once, then reuse.
//
// A `thread_local!`, because the texture names it holds belong to the GL context of the thread that
// uploaded them: the render thread, the only one that draws. (The entries have no destructor, so
// nothing runs GL at thread exit; the textures live for the process, as `CACHE` never evicts.)
struct Entry {
    key: Key,
    px: i32,
    tex: c_uint,
    uv: [f32; 4],
}

/// One atlas shared by every small icon mask, so all icon draws can batch in one call.
struct Atlas {
    tex: c_uint,
    size: i32,
    x: i32,
    y: i32,
    row_h: i32,
}

thread_local! {
    static ATLAS: RefCell<Atlas> = const { RefCell::new(Atlas { tex: 0, size: 0, x: 0, y: 0, row_h: 0 }) };
    static BATCH: RefCell<Option<Vec<PendingIcon>>> = const { RefCell::new(None) };
}

struct PendingIcon {
    tex: c_uint,
    quad: nuvio_render::TexQuad,
}

/// Start collecting icon draws for one batched flush (call before drawing a page).
pub fn begin_batch() {
    BATCH.with(|b| *b.borrow_mut() = Some(Vec::new()));
}

/// Draw all icons queued since [`begin_batch`], grouped into one call per atlas texture.
pub fn flush_batch() {
    let Some(items) = BATCH.with(|b| b.borrow_mut().take()) else {
        return;
    };
    let mut i = 0;
    while i < items.len() {
        let tex = items[i].tex;
        let mut j = i + 1;
        while j < items.len() && items[j].tex == tex {
            j += 1;
        }
        let quads: Vec<nuvio_render::TexQuad> = items[i..j].iter().map(|p| p.quad).collect();
        if !(tex != 0 && nuvio_render::draw_tex_quads(tex, &quads)) {
            for q in &quads {
                nuvio_gfx::gfx::draw_tex_uv(
                    tex,
                    uv_crop(q.uv),
                    q.x,
                    q.y,
                    q.w,
                    q.h,
                    0.0,
                    q.tint.as_ptr(),
                );
            }
        }
        i = j;
    }
}

/// WHICH glyph a cache entry rasterizes: one of the app's own [`Icon`]s, or an [`Svg`] a package
/// supplied (keyed by the hash of its source, so a changed asset is a new entry, never a stale one).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Key {
    Builtin(Icon),
    Package(u64),
}

/// A glyph drawn from SVG SOURCE the app does not ship — a HUD package's asset. `key` identifies
/// the source in the texture cache ([`Svg::new`] derives it from the text); the mask is rasterized
/// and cached exactly as a built-in icon's is, at the size it is drawn, and (like every entry) lives
/// for the process: the cache grows by one entry per distinct (asset, size) a package draws.
#[derive(Clone, Copy)]
pub struct Svg<'a> {
    pub key: u64,
    pub src: &'a str,
}
impl<'a> Svg<'a> {
    pub fn new(src: &'a str) -> Self {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        src.hash(&mut h);
        Self {
            key: h.finish(),
            src,
        }
    }
}
thread_local! {
    static CACHE: RefCell<Vec<Entry>> = const { RefCell::new(Vec::new()) };
}

// Antialias the way text does — rasterise the vector at the *exact* draw size and keep nanosvg's own
// coverage-AA edge (SS = 1: no supersample). The old path rasterised SS× larger and let GL minify it
// down, but GL_LINEAR only samples 2×2 texels for an SS×SS footprint, so it under-filtered and
// re-aliased the edge (and GLES2 can't mipmap these NPOT masks). Drawing 1:1 keeps the edge crisp.
// `downsample_alpha` then just normalises rgb → white so straight-alpha edges never fringe dark.
// (Bump SS to supersample + box-downsample here if a size ever looks jaggy.)
const SS: i32 = 1;

/// The largest square any icon is ever rasterized at — the page read-out's 112px glyph
/// (`ui::widgets::StatusOverlay::GLYPH_SIZE`), the largest consumer today. `icon_raster_px`
/// clamps to this so a runaway caller cannot blow the texture cache open-ended — `tex_for` keys
/// `CACHE` on the CLAMPED size, not the caller's raw `px` (each distinct `(Icon, clamped px)`
/// pair keeps its own GL texture for the process lifetime — `CACHE` never evicts), so every
/// runaway `px` above this cap collapses onto the same one entry rather than minting a new
/// texture per distinct oversized value — while staying wide enough that every size this
/// codebase actually draws — including the page glyph's shrink toward
/// `StatusOverlay::GLYPH_MIN_SIZE` when `glyph_ceiling` is tight — rasterizes 1:1 rather than
/// being upscaled from a smaller raster and going soft. Raise this, not the clamp's magic number,
/// if a future icon needs to draw larger still.
const MAX_ICON_PX: i32 = 112;
/// The pixel size `tex_for` actually rasterizes a draw of `px` at, before `render_scale`'s
/// multiply. Split out so a host test can assert a real draw size survives the clamp instead of
/// a bypassed `rasterize()` call at a hand-picked size — which is how the clamp sitting at 96
/// silently downscaled the 112px page glyph (soft on a real panel) with every existing icon test
/// still green, since none of them rasterized through this function at all.
pub fn icon_raster_px(px: i32) -> i32 {
    px.clamp(8, MAX_ICON_PX)
}

fn cached_texture(
    key: Key,
    px: i32,
    make: impl FnOnce(i32) -> Option<Vec<u8>>,
) -> (c_uint, [f32; 4]) {
    // Keyed on the CLAMPED size, not the caller's raw `px`: two different `px` values that
    // land on the same `icon_raster_px` result rasterize identically, so they share one
    // texture instead of minting a duplicate. This is also what makes `MAX_ICON_PX`'s own
    // doc claim ("a runaway caller cannot blow the cache open-ended") actually true: keyed on
    // the raw `px`, a caller sweeping through distinct oversized values still minted one
    // entry per value, unbounded, the clamp having capped only the RASTER, not the cache.
    let raster_px = icon_raster_px(px);
    // The cell is borrowed only for the lookup and, below, for the push: the rasteriser and the
    // upload run with no borrow held, so nothing they call can meet one.
    if let Some(found) = CACHE.with(|cache| {
        cache
            .borrow()
            .iter()
            .find(|e| e.key == key && e.px == raster_px)
            .map(|e| (e.tex, e.uv))
    }) {
        return found;
    }
    // `render_scale` is the simulator's supersampling (1 on a television): the mask is
    // rasterised at physical size and still drawn into the same logical rect.
    let target = raster_px * nuvio_base::surface::render_scale();
    let (tex, uv) = match make(target) {
        Some(mask) => upload_atlas(target, &mask),
        None => (0, nuvio_gfx::gfx::UV_FULL),
    };
    CACHE.with(|cache| {
        cache.borrow_mut().push(Entry {
            key,
            px: raster_px,
            tex,
            uv,
        })
    });
    (tex, uv)
}

/// Built-in icon: pre-rendered 224 px alpha mask decoded and area-filtered to the draw size.
/// This ships no SVG parser in the television binary and skips per-size vector work.
fn tex_for_png(key: Key, png: &'static [u8], px: i32) -> (c_uint, [f32; 4]) {
    cached_texture(key, px, |target| {
        let (sw, sh, rgba) = nuvio_gfx::img::img_decode_owned(png)?;
        resample_alpha(&rgba, sw as i32, sh as i32, target)
    })
}

/// Package-supplied SVG source: still rasterized at the exact draw size (the shipped app only
/// draws built-in icons; `nuvio_gfx::svg` is compiled in with the `test-support` feature).
fn tex_for(key: Key, svg: &str, px: i32) -> (c_uint, [f32; 4]) {
    cached_texture(key, px, |target| {
        let hi = target * SS;
        let rgba = nuvio_gfx::svg::rasterize(svg, hi, hi)?;
        Some(downsample_alpha(&rgba, hi, SS))
    })
}

/// Box-filter the source mask (RGBA, white rgb + coverage alpha) to a `dw` x `dw` mask. The
/// 224 px source is filtered by area on downscale (clean AA edges) and bilinearly on upscale.
/// Output stays RGBA with white rgb: the icon image programs multiply `c.rgb * tint.rgb` and
/// read `c.a` as coverage, so an alpha-only GL_ALPHA texture would render black.
fn resample_alpha(src: &[u8], sw: i32, sh: i32, dw: i32) -> Option<Vec<u8>> {
    if sw <= 0 || sh <= 0 || dw <= 0 || src.len() < (sw as usize * sh as usize * 4) {
        return None;
    }
    let mut out = vec![0u8; (dw * dw * 2) as usize];
    let scale_x = sw as f32 / dw as f32;
    let scale_y = sh as f32 / dw as f32;
    for ty in 0..dw {
        for tx in 0..dw {
            let alpha = if dw <= sw {
                let x0 = tx as f32 * scale_x;
                let x1 = (tx + 1) as f32 * scale_x;
                let y0 = ty as f32 * scale_y;
                let y1 = (ty + 1) as f32 * scale_y;
                let mut sum = 0.0f32;
                let mut weight = 0.0f32;
                for sy in y0.floor() as i32..(y1.ceil() as i32).min(sh) {
                    let wy = (y1.min((sy + 1) as f32) - y0.max(sy as f32)).max(0.0);
                    if wy <= 0.0 {
                        continue;
                    }
                    for sx in x0.floor() as i32..(x1.ceil() as i32).min(sw) {
                        let wx = (x1.min((sx + 1) as f32) - x0.max(sx as f32)).max(0.0);
                        if wx <= 0.0 {
                            continue;
                        }
                        let w = wx * wy;
                        let a = src[((sy * sw + sx) * 4 + 3) as usize] as f32;
                        sum += a * w;
                        weight += w;
                    }
                }
                if weight > 0.0 {
                    sum / weight
                } else {
                    0.0
                }
            } else {
                let sx = ((tx as f32 + 0.5) * scale_x - 0.5).clamp(0.0, (sw - 1) as f32);
                let sy = ((ty as f32 + 0.5) * scale_y - 0.5).clamp(0.0, (sh - 1) as f32);
                let x0 = sx.floor() as i32;
                let x1 = (x0 + 1).min(sw - 1);
                let y0 = sy.floor() as i32;
                let y1 = (y0 + 1).min(sh - 1);
                let fx = sx - x0 as f32;
                let fy = sy - y0 as f32;
                let a = |x: i32, y: i32| src[((y * sw + x) * 4 + 3) as usize] as f32;
                let top = a(x0, y0) * (1.0 - fx) + a(x1, y0) * fx;
                let bot = a(x0, y1) * (1.0 - fx) + a(x1, y1) * fx;
                top * (1.0 - fy) + bot * fy
            };
            let a = alpha.round().clamp(0.0, 255.0) as u8;
            let base = ((ty * dw + tx) * 2) as usize;
            // (luma = white, alpha = coverage) so the mask multiplied by a tint keeps its colour.
            out[base] = 255;
            out[base + 1] = a;
        }
    }
    Some(out)
}

/// Upload a rasterized mask, or — in a HOST TEST — do not.
///
/// The same seam, and the same reason, as `underlay::upload`: the test binary LINKS OpenGL but
/// never creates a context, so `glGenTextures` dereferences a null dispatch table and takes the
/// whole binary down. A host test that draws a whole page descriptively (`frame::backdrop::discover`)
/// reaches this through the page header's icons; it is handed a stand-in name per cache entry,
/// specced in `nuvio_gfx::tex_ledger` as the real upload would be, so the paint the icon declares still
/// carries a texture and the cache keeps its one-entry-per-size shape.
fn upload(side: i32, px: &[u8]) -> c_uint {
    #[cfg(not(any(test, feature = "test-support")))]
    {
        nuvio_gfx::gfx::upload_mask(0, side, side, px.as_ptr())
    }
    #[cfg(any(test, feature = "test-support"))]
    {
        use std::sync::atomic::{AtomicU32, Ordering};
        let _ = px;
        /// Far above any name a test hand-picks for its own stand-in fields.
        const STAND_IN_BASE: u32 = 0x4943_0000;
        static NEXT: AtomicU32 = AtomicU32::new(STAND_IN_BASE);
        let tex = NEXT.fetch_add(1, Ordering::Relaxed);
        nuvio_gfx::gfx::tex_ledger::specified_mask(tex, side, side);
        tex
    }
}

/// Put one mask into the shared atlas, returning `(texture, uv)`. On a test host there is no GL
/// context, so the stand-in per-entry texture path is used unchanged.
fn upload_atlas(side: i32, mask: &[u8]) -> (c_uint, [f32; 4]) {
    #[cfg(any(test, feature = "test-support"))]
    {
        (upload(side, mask), nuvio_gfx::gfx::UV_FULL)
    }
    #[cfg(not(any(test, feature = "test-support")))]
    {
        ATLAS.with(|cell| {
            let mut a = cell.borrow_mut();
            if a.tex == 0 {
                let size = if nuvio_base::surface::render_scale() > 1 {
                    2048
                } else {
                    1024
                };
                let tex = nuvio_gfx::gfx::mask_atlas_create(size);
                if tex == 0 {
                    return (0, nuvio_gfx::gfx::UV_FULL);
                }
                *a = Atlas {
                    tex,
                    size,
                    x: 0,
                    y: 0,
                    row_h: 0,
                };
            }
            const GAP: i32 = 2;
            if a.x + side > a.size {
                a.x = 0;
                a.y += a.row_h + GAP;
                a.row_h = 0;
            }
            if a.y + side > a.size {
                // Atlas full: fall back to a standalone mask texture for this entry.
                return (upload(side, mask), nuvio_gfx::gfx::UV_FULL);
            }
            let (x, y) = (a.x, a.y);
            nuvio_gfx::gfx::mask_atlas_upload(a.tex, x, y, side, side, mask.as_ptr());
            a.x += side + GAP;
            a.row_h = a.row_h.max(side);
            let inv = 1.0 / a.size as f32;
            (
                a.tex,
                [
                    x as f32 * inv,
                    y as f32 * inv,
                    (x + side) as f32 * inv,
                    (y + side) as f32 * inv,
                ],
            )
        })
    }
}

/// Box-average each `ss` x `ss` block of the supersampled mask into one output texel,
/// written as the two-byte `(white, coverage)` luma/alpha pair `upload_mask` takes.
fn downsample_alpha(src: &[u8], sw: i32, ss: i32) -> Vec<u8> {
    let dw = sw / ss;
    let mut out = vec![0u8; (dw * dw * 2) as usize];
    let n = (ss * ss) as u32;
    for y in 0..dw {
        for x in 0..dw {
            let mut a = 0u32;
            for jy in 0..ss {
                for jx in 0..ss {
                    a += src[(((y * ss + jy) * sw + (x * ss + jx)) * 4 + 3) as usize] as u32;
                }
            }
            let v = (a / n) as u8;
            let base = ((y * dw + x) * 2) as usize;
            out[base] = 255;
            out[base + 1] = v;
        }
    }
    out
}

/// Draw icon `id` filling `r` (rasterized+cached at r's pixel size), tinted `tint` (a white mask
/// times the tint = a solid-colour icon; tint alpha fades it). No-op if rasterization failed.
pub fn draw(p: Painter, id: Icon, r: Rect, tint: [f32; 4]) {
    draw_raster(p, id, r, r.w.max(r.h).round() as i32, tint);
}

/// [`draw`] with the RASTER's size chosen by the caller instead of read off `r`: the mask cached at
/// `raster_px` is stretched over `r`. For a glyph whose box moves continuously (a control popping
/// on its lift spring) so the mask it is drawn from stays ONE texture for the whole motion: sized
/// from `r`, the cache key would change at each whole pixel the box crosses, and the glyph would be
/// re-rasterized (a different edge, with nothing moving) on the frame the spring settles. At
/// `r.w == raster_px` this is exactly [`draw`], 1:1.
pub fn draw_raster(p: Painter, id: Icon, r: Rect, raster_px: i32, tint: [f32; 4]) {
    let px = raster_px;
    // A text-recording painter submits no primitive; rasterising the mask for it would only
    // spend the transition's prewarm budget on something it then does not draw.
    if px <= 0 || p.is_recording() {
        #[cfg(any(test, feature = "test-support"))]
        if p.is_recording() {
            crate::draw_census::note_icon(id, p.place(r));
        }
        return;
    }
    let (tex, uv) = tex_for_png(Key::Builtin(id), src_png(id), px);
    blit(p, tex, uv, r, tint);
}

/// [`draw`] for a package's [`Svg`]: the same mask, cache and 1:1 snap, a different source.
pub fn draw_svg(p: Painter, svg: Svg<'_>, r: Rect, tint: [f32; 4]) {
    draw_svg_raster(p, svg, r, r.w.max(r.h).round() as i32, tint);
}

/// [`draw_svg`] with the raster size chosen by the caller — [`draw_raster`]'s contract for a glyph
/// whose box moves on a spring.
pub fn draw_svg_raster(p: Painter, svg: Svg<'_>, r: Rect, raster_px: i32, tint: [f32; 4]) {
    if raster_px <= 0 || p.is_recording() {
        #[cfg(any(test, feature = "test-support"))]
        if p.is_recording() {
            crate::draw_census::note_svg(svg.key, p.place(r));
        }
        return;
    }
    let (tex, uv) = tex_for(Key::Package(svg.key), svg.src, raster_px);
    blit(p, tex, uv, r, tint);
}

fn blit(p: Painter, tex: c_uint, uv: [f32; 4], r: Rect, tint: [f32; 4]) {
    if tex == 0 {
        return;
    }
    // 1:1 mask — snap the COMPOSITED origin (fold the painter translate, snap, unfold),
    // same contract as text; see nuvio_gfx::snap.
    let r = Rect::new(
        nuvio_gfx::gfx::snap(r.x + p.dx) - p.dx,
        nuvio_gfx::gfx::snap(r.y + p.dy) - p.dy,
        r.w,
        r.h,
    );
    let m = p.batch_place(r);
    let t = p.batch_tint(tint);
    let queued = BATCH.with(|b| {
        let mut slot = b.borrow_mut();
        if let Some(list) = slot.as_mut() {
            list.push(PendingIcon {
                tex,
                quad: nuvio_render::TexQuad {
                    x: m.x,
                    y: m.y,
                    w: m.w,
                    h: m.h,
                    uv,
                    tint: t,
                },
            });
            true
        } else {
            false
        }
    });
    if !queued {
        p.tex_uv(tex, uv_crop(uv), r, 0.0, tint);
    }
}

/// Batch quads carry the atlas sub-rect as `[u0, v0, u1, v1]`; `draw_tex_uv` takes the crop as
/// `[offset.x, offset.y, scale.x, scale.y]`, so a direct (non-batched) draw needs this conversion
/// or it samples a garbage window of the atlas.
fn uv_crop(uv: [f32; 4]) -> [f32; 4] {
    [uv[0], uv[1], uv[2] - uv[0], uv[3] - uv[1]]
}

#[cfg(test)]
mod uv_crop_tests {
    use super::uv_crop;

    #[test]
    fn atlas_uv_rect_becomes_offset_and_scale() {
        assert_eq!(uv_crop([0.25, 0.5, 0.75, 1.0]), [0.25, 0.5, 0.5, 0.5]);
        assert_eq!(uv_crop(nuvio_gfx::gfx::UV_FULL), nuvio_gfx::gfx::UV_FULL);
    }
}

#[cfg(test)]
mod ink_tests {
    use super::*;

    /// **The transport family shares one band, and `Play` is the documented exception.** This is
    /// the invariant `player_hud`'s slot depends on — it scales every mark by
    /// `band(Pause) / band(id)` so the read-out never shifts weight as the state flips — and the
    /// way it breaks is a FIFTH transport glyph added later, authored to its own box, with nothing
    /// to notice. A `Skip +10` chevron pair is the obvious next one.
    #[test]
    fn the_transport_family_is_one_band() {
        let b = band(Icon::Pause);
        for id in [Icon::Rewind, Icon::FastForward] {
            assert_eq!(band(id), b, "every travel mark must share pause's band");
        }
        assert_ne!(
            band(Icon::Play),
            b,
            "play.svg is the off-band member; the scale exists for it"
        );
    }

    /// Ink bounds are ordered and inside the viewBox — the shape every caller assumes.
    #[test]
    fn ink_bounds_are_sane() {
        for id in [
            Icon::Pause,
            Icon::Play,
            Icon::Rewind,
            Icon::FastForward,
            Icon::Chevron,
            Icon::ChevronLeft,
            Icon::ChevronDown,
            Icon::ChevronUp,
            Icon::Check,
            Icon::Sort,
        ] {
            let (l, r) = ink_x(id);
            assert!(
                (0.0..1.0).contains(&l) && r > l && r <= 1.0,
                "ink_x {l}..{r} out of shape"
            );
        }
    }

    /// **The crumb's chevron is the row chevron reflected, not a second drawing.** They share an
    /// [`ink_x`] entry, so the day somebody re-draws either asset to different bounds the shared
    /// entry becomes a lie for one of them with nothing to notice — the exact failure `ink_x`'s
    /// own doc was written about. Reflection about x=12 is checkable from the sources themselves.
    #[test]
    fn the_crumb_chevron_is_the_row_chevron_mirrored() {
        assert_eq!(ink_x(Icon::ChevronLeft), ink_x(Icon::Chevron));
        assert!(src(Icon::Chevron).contains(r#"d="M9 6l6 6-6 6""#));
        assert!(src(Icon::ChevronLeft).contains(r#"d="M15 6l-6 6 6 6""#));
    }

    /// The fold chevrons' `ink_x` is their asset's own bounds (path x 6..18, stroke 3), and the up
    /// mark is the down mark reflected about y=12, so one entry serves the pair.
    #[test]
    fn the_fold_chevrons_ink_matches_their_assets() {
        assert_eq!(ink_x(Icon::ChevronDown), ink_x(Icon::ChevronUp));
        assert!(src(Icon::ChevronDown).contains(r#"d="M6 9l6 6 6-6""#));
        assert!(src(Icon::ChevronUp).contains(r#"d="M6 15l6-6 6 6""#));
        let (l, r) = ink_x(Icon::ChevronDown);
        assert!((l - (6.0 - 1.5) / 24.0).abs() < 1e-6 && (r - (18.0 + 1.5) / 24.0).abs() < 1e-6);
    }

    /// The sort mark's `ink_x` is its asset's own bounds (the long bar's path x 4..20 and the
    /// 2.2-unit stroke's 1.1 each side), and it rasterizes clean at the header's 26 px (and 4x):
    /// full opacity reached, no ink on the border, the board's three decreasing bars.
    #[test]
    fn the_sort_mark_matches_its_asset_and_rasterizes_clean() {
        let svg = src(Icon::Sort);
        // The Design System's own `sort.svg`, byte for byte (its one source of truth for the geometry).
        assert_eq!(
            svg.trim_end(),
            concat!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#ffffff" "##,
                r#"stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M4 7L20 7M7 12L17 12M10 17L14 17"></path></svg>"#
            )
        );
        assert!(svg.contains(r#"d="M4 7L20 7M7 12L17 12M10 17L14 17""#));
        assert!(svg.contains(r#"stroke-width="2.2""#) && svg.contains(r#"stroke-linecap="round""#));
        let (l, r) = ink_x(Icon::Sort);
        assert!((l - (4.0 - 1.1) / 24.0).abs() < 1e-6 && (r - (20.0 + 1.1) / 24.0).abs() < 1e-6);
        for px in [26, 104] {
            let px = icon_raster_px(px);
            let rgba = nuvio_gfx::svg::rasterize(svg, px, px).expect("the sort mark rasterizes");
            assert_eq!(rgba.len(), (px * px * 4) as usize);
            let alpha = |x: i32, y: i32| rgba[((y * px + x) * 4 + 3) as usize];
            assert_eq!(
                (0..px)
                    .flat_map(|y| (0..px).map(move |x| alpha(x, y)))
                    .max(),
                Some(255),
                "never full at {px}px"
            );
            for i in 0..px {
                for (x, y) in [(i, 0), (i, px - 1), (0, i), (px - 1, i)] {
                    assert_eq!(alpha(x, y), 0, "ink on the border at {px}px ({x},{y})");
                }
            }
            // Three bars, each shorter than the last: the ink in the middle row of each bar's band
            // is wider for the top bar than the middle, and for the middle than the bottom.
            let ink_in_row = |unit: f32| {
                (0..px)
                    .filter(|&x| alpha(x, (unit / 24.0 * px as f32) as i32) > 127)
                    .count()
            };
            assert!(ink_in_row(7.0) > ink_in_row(12.0) && ink_in_row(12.0) > ink_in_row(17.0));
        }
    }

    #[test]
    fn the_trash_mark_rasterizes_at_menu_size_without_clipping() {
        for px in [26, 104] {
            let rgba =
                nuvio_gfx::svg::rasterize(src(Icon::Trash), px, px).expect("trash rasterizes");
            let alpha = |x: i32, y: i32| rgba[((y * px + x) * 4 + 3) as usize];
            assert_eq!(
                (0..px)
                    .flat_map(|y| (0..px).map(move |x| alpha(x, y)))
                    .max(),
                Some(255)
            );
            for i in 0..px {
                for (x, y) in [(i, 0), (i, px - 1), (0, i), (px - 1, i)] {
                    assert_eq!(alpha(x, y), 0, "trash clips at {px}px ({x},{y})");
                }
            }
        }
    }

    #[test]
    fn agreement_art_stays_inside_the_nanosvg_subset() {
        let svg = src(Icon::Agreement);
        assert!(svg.contains("<path"));
        for unsupported in ["<filter", "feDropShadow", "<image", "<foreignObject"] {
            assert!(
                !svg.contains(unsupported),
                "agreement asset uses unsupported {unsupported}"
            );
        }
    }

    /// Every one of the twelve read-out marks (spec "1A") rasterizes at the size
    /// `StatusOverlay::page`'s glyph actually draws them at (112px, this family's only draw
    /// size) — `nuvio_gfx::svg::rasterize` returns `Some`, reaches full opacity somewhere inside the
    /// mask (nanosvg did not silently fail to fill the shape), and leaves the outermost ring of
    /// pixels untouched (no ink on the border), the same two checks the module doc's own
    /// authoring contract asks a human to grade by eye.
    #[test]
    fn every_readout_glyph_rasterizes_clean_at_its_draw_size() {
        // Routed through `icon_raster_px`, the SAME clamp `tex_for` applies to a real draw —
        // not a bypassed `rasterize()` call at a hand-picked size. This is what catches a clamp
        // sitting below the page glyph's natural size again: `icon_raster_px(112)` would come
        // back 96 under the old cap, and every assertion below would then be grading a 96px
        // raster while believing it was 112.
        let px = icon_raster_px(112);
        assert_eq!(
            px, 112,
            "the page glyph's 112px draw size must survive the production clamp"
        );
        for id in [
            Icon::ClockBadgeAlert,
            Icon::CloudBadgeAlert,
            Icon::GlobeBadgeMinus,
            Icon::GlobeBadgeQuestion,
            Icon::KeyBadgeAlert,
            Icon::LockBadgeAlert,
            Icon::PeopleBadgeAlert,
            Icon::PersonBadgeXmark,
            Icon::ServerBadgeMinus,
            Icon::ServerBadgePlus,
            Icon::ServerBadgeXmark,
            Icon::WifiSlash,
        ] {
            let rgba = nuvio_gfx::svg::rasterize(src(id), px, px)
                .unwrap_or_else(|| panic!("{id:?} failed to rasterize at {px}px"));
            assert_eq!(
                rgba.len(),
                (px * px * 4) as usize,
                "{id:?} wrong buffer size"
            );
            let alpha = |x: i32, y: i32| rgba[((y * px + x) * 4 + 3) as usize];
            let max_alpha = (0..px)
                .flat_map(|y| (0..px).map(move |x| alpha(x, y)))
                .max()
                .unwrap();
            assert_eq!(
                max_alpha, 255,
                "{id:?} never reaches full opacity at {px}px"
            );
            for x in 0..px {
                assert_eq!(alpha(x, 0), 0, "{id:?} has ink on the top border");
                assert_eq!(alpha(x, px - 1), 0, "{id:?} has ink on the bottom border");
            }
            for y in 0..px {
                assert_eq!(alpha(0, y), 0, "{id:?} has ink on the left border");
                assert_eq!(alpha(px - 1, y), 0, "{id:?} has ink on the right border");
            }
        }
    }

    /// The collection mark at the sizes its tiles draw it (`collection_tile::glyph_px` of each
    /// page's RESTING tile width; a focus pop does not change the size, the card's zoom grows the
    /// cached mask): full opacity inside, nothing on the border.
    #[test]
    fn the_collection_mark_rasterizes_clean_at_its_tile_sizes() {
        for px in [64, 72, 76, 80, 84] {
            let rgba = nuvio_gfx::svg::rasterize(src(Icon::Collection), px, px)
                .unwrap_or_else(|| panic!("Collection failed to rasterize at {px}px"));
            let alpha = |x: i32, y: i32| rgba[((y * px + x) * 4 + 3) as usize];
            let max_alpha = (0..px)
                .flat_map(|y| (0..px).map(move |x| alpha(x, y)))
                .max()
                .unwrap();
            assert_eq!(
                max_alpha, 255,
                "Collection never reaches full opacity at {px}px"
            );
            for i in 0..px {
                for (x, y) in [(i, 0), (i, px - 1), (0, i), (px - 1, i)] {
                    assert_eq!(
                        alpha(x, y),
                        0,
                        "Collection has ink on the border at {px}px ({x},{y})"
                    );
                }
            }
        }
    }

    /// **Every size a `glyph_ceiling` shrink (the Collection header's) can actually land the page glyph at
    /// rasterizes 1:1 too**, not just the natural 112px — `StatusOverlay::glyph_rect` scales
    /// continuously between `GLYPH_MIN_SIZE` (56, below which it draws nothing) and `GLYPH_SIZE`
    /// (112), and every value in that range must clear `MAX_ICON_PX` unclamped or a shrunk glyph
    /// goes soft exactly where the ceiling put it. One representative mark (rasterizing all
    /// twelve at every size would be redundant with the test above, which already grades all
    /// twelve at 112) is enough to catch a clamp regression at the sizes that matter.
    #[test]
    fn the_glyph_shrink_range_rasterizes_1to1_through_the_production_clamp() {
        for size in [56, 64, 76, 88, 96, 104, 112] {
            assert_eq!(
                icon_raster_px(size),
                size,
                "size {size}px (inside the glyph's shrink range) was clamped — MAX_ICON_PX must cover it"
            );
            let rgba = nuvio_gfx::svg::rasterize(src(Icon::WifiSlash), size, size)
                .unwrap_or_else(|| panic!("WifiSlash failed to rasterize at {size}px"));
            let alpha = |x: i32, y: i32| rgba[((y * size + x) * 4 + 3) as usize];
            let max_alpha = (0..size)
                .flat_map(|y| (0..size).map(move |x| alpha(x, y)))
                .max()
                .unwrap();
            assert_eq!(
                max_alpha, 255,
                "WifiSlash never reaches full opacity at {size}px"
            );
        }
    }

    /// The `d` attribute's coordinates as `(x, y)` pairs. The Watchlist assets are baked absolute
    /// `M`/`z` paths of bare coordinate pairs, so splitting on letters and whitespace is exact.
    fn path_points(svg: &str) -> Vec<(f32, f32)> {
        let start = svg.find(" d=\"").expect("asset has a path") + 4;
        let d = &svg[start..start + svg[start..].find('"').unwrap()];
        let nums: Vec<f32> = d
            .split(|c: char| c.is_ascii_alphabetic() || c.is_whitespace())
            .filter(|t| !t.is_empty())
            .map(|t| t.parse().unwrap())
            .collect();
        assert_eq!(nums.len() % 2, 0, "path is not coordinate pairs");
        nums.chunks(2).map(|p| (p[0], p[1])).collect()
    }

    /// The five Watchlist marks rasterize at the two sizes the Watchlist draws them at (the 28px
    /// control-size mark and the 112px read-out) through the production clamp: full opacity reached,
    /// no ink on the border. Same two checks the read-out family is graded by.
    #[test]
    fn the_watchlist_marks_rasterize_clean_at_28_and_112() {
        for id in [
            Icon::Bookmark,
            Icon::BookmarkFill,
            Icon::Clock,
            Icon::ServerSlash,
            Icon::CircleSlash,
        ] {
            for px in [28, 112] {
                let px = icon_raster_px(px);
                let rgba = nuvio_gfx::svg::rasterize(src(id), px, px)
                    .unwrap_or_else(|| panic!("{id:?} failed to rasterize at {px}px"));
                assert_eq!(
                    rgba.len(),
                    (px * px * 4) as usize,
                    "{id:?} wrong buffer size"
                );
                let alpha = |x: i32, y: i32| rgba[((y * px + x) * 4 + 3) as usize];
                let max_alpha = (0..px)
                    .flat_map(|y| (0..px).map(move |x| alpha(x, y)))
                    .max()
                    .unwrap();
                assert_eq!(
                    max_alpha, 255,
                    "{id:?} never reaches full opacity at {px}px"
                );
                for i in 0..px {
                    for (x, y) in [(i, 0), (i, px - 1), (0, i), (px - 1, i)] {
                        assert_eq!(
                            alpha(x, y),
                            0,
                            "{id:?} has ink on the border at {px}px ({x},{y})"
                        );
                    }
                }
            }
        }
    }

    /// [`mark_zoom`] is derived from the tomato asset's own disc and viewBox, so a re-drawn body
    /// (a different `r`, a different viewBox) fails here instead of drifting from the board's 15 px.
    #[test]
    fn the_tomato_zoom_puts_its_body_at_the_boards_15_px_in_a_20_px_box() {
        let number_after = |svg: &str, key: &str| -> Vec<f32> {
            let at = svg.find(key).expect(key) + key.len();
            svg[at..]
                .split('"')
                .next()
                .unwrap()
                .split_whitespace()
                .map(|n| n.parse().unwrap())
                .collect()
        };
        let svg = src(Icon::Tomato);
        let (view, r) = (
            number_after(svg, "viewBox=\""),
            number_after(svg, " r=\"")[0],
        );
        assert_eq!(view[2], view[3], "a square viewBox");
        for id in [Icon::Tomato, Icon::TomatoCalyx, Icon::TomatoHollow] {
            assert_eq!(
                src(id)
                    .split("viewBox=\"")
                    .nth(1)
                    .unwrap()
                    .split('"')
                    .next(),
                svg.split("viewBox=\"").nth(1).unwrap().split('"').next(),
                "the layers of one mark share a viewBox and a zoom"
            );
            let body = 20.0 * mark_zoom(id) * (2.0 * r) / view[2];
            assert!(
                (body - 15.0).abs() < 0.05,
                "{id:?}: the body of a 20 px tomato box is {body} px"
            );
        }
        assert_eq!(mark_zoom(Icon::Crowd), 1.0);
    }

    /// The Watchlist marks' `ink_x` and `band` entries are the bounds of their own assets, not
    /// transcriptions of them: the same drift guard `the_crumb_chevron_is_the_row_chevron_mirrored`
    /// gives the chevron, measured from the path data this time.
    #[test]
    fn the_watchlist_marks_ink_entries_match_their_assets() {
        for id in [
            Icon::Bookmark,
            Icon::BookmarkFill,
            Icon::Clock,
            Icon::ServerSlash,
            Icon::CircleSlash,
        ] {
            let pts = path_points(src(id));
            let xs = pts.iter().map(|p| p.0);
            let ys = pts.iter().map(|p| p.1);
            let (min_x, max_x) = (
                xs.clone().fold(f32::MAX, f32::min),
                xs.fold(f32::MIN, f32::max),
            );
            let (min_y, max_y) = (
                ys.clone().fold(f32::MAX, f32::min),
                ys.fold(f32::MIN, f32::max),
            );
            let (l, r) = ink_x(id);
            assert!(
                (l - min_x / 24.0).abs() < 0.005,
                "{id:?} ink left {l} vs asset {}",
                min_x / 24.0
            );
            assert!(
                (r - max_x / 24.0).abs() < 0.005,
                "{id:?} ink right {r} vs asset {}",
                max_x / 24.0
            );
            let height = (max_y - min_y) / 24.0;
            assert!(
                (band(id) - height).abs() < 0.005,
                "{id:?} band {} vs asset {height}",
                band(id)
            );
        }
    }

    #[test]
    fn shipped_png_masks_decode_and_filter_cleanly() {
        for id in [Icon::Sort, Icon::Check, Icon::Play, Icon::Pause, Icon::Star] {
            let (sw, sh, rgba) =
                nuvio_gfx::img::img_decode_owned(src_png(id)).expect("png decodes");
            assert_eq!((sw, sh), (224, 224));
            for px in [24, 26, 112] {
                let out = resample_alpha(&rgba, sw as i32, sh as i32, px).unwrap();
                assert_eq!(out.len(), (px * px * 2) as usize);
                let max_alpha = out.iter().skip(1).step_by(2).copied().max().unwrap();
                assert!(max_alpha >= 240, "{id:?} at {px}px: max alpha {max_alpha}");
                assert!(out[1] <= 8, "{id:?} at {px}px: ink on the top-left border");
                let last = out.len() - 1;
                assert!(
                    out[last] <= 8,
                    "{id:?} at {px}px: ink on the bottom-right border"
                );
            }
        }
    }
}
