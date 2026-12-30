//! Skip intro / recap / credits and next-episode prompting state machine.
//! Design: docs/SKIP-INTRO-DESIGN.md. No drawing, network or player types here.
#![cfg_attr(not(feature = "wayland"), allow(dead_code))]

use std::time::{Duration, Instant};

const SETTLE: Duration = Duration::from_secs(1);
const OFFER: Duration = Duration::from_secs(8);
/// OK keeps its ordinary job this long after the prompt lights: the press was meant for the film.
const OK_GUARD: Duration = Duration::from_millis(500);
const MIN_LEFT_MS: i64 = 5_000;
const TAIL_MS: i64 = 20_000;
const STAY_MS: i64 = 25_000;
const COUNTDOWN_MS: i64 = 10_000;
const STORY_AFTER_MS: i64 = 10_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SegmentKind {
    Intro,
    Recap,
    Credits,
}

/// `end_ms: None` runs to the end of the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Segment {
    pub kind: SegmentKind,
    pub start_ms: i64,
    pub end_ms: Option<i64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Offer {
    Skip { kind: SegmentKind, to_ms: i64 },
    Next,
}

/// The next episode's source lookup.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Lookup {
    #[default]
    Finding,
    Ready,
    Missing,
}

/// Next episode details, derived from Cinemeta's video list (no provider needed).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NextEpisode {
    pub video_id: String,
    pub label: String,
    pub title: String,
}

/// What the player is doing this tick.
#[derive(Clone, Copy, Debug)]
pub struct Now {
    pub at: Instant,
    pub pos_ms: i64,
    pub duration_ms: Option<i64>,
    /// Controls, rest pill or track list are up, or playback is paused.
    pub open: bool,
    /// Loading, or a jump is in flight.
    pub busy: bool,
    pub lookup: Lookup,
}

pub struct Prompts {
    segments: Vec<Segment>,
    has_next: bool,
    /// The Settings switch, and fewer than three episodes started by themselves in a row.
    pub advance: bool,
    due: Option<Offer>,
    settle_from: Option<Instant>,
    shown_at: Option<Instant>,
    lit_at: Option<Instant>,
    spent: bool,
    refused: bool,
    announced: bool,
}

impl Prompts {
    pub fn new(segments: Vec<Segment>, has_next: bool, advance: bool) -> Self {
        Self {
            segments,
            has_next,
            advance,
            due: None,
            settle_from: None,
            shown_at: None,
            lit_at: None,
            spent: false,
            refused: false,
            announced: false,
        }
    }

    /// The provider answers after playback has started.
    pub fn set_segments(&mut self, segments: Vec<Segment>) {
        self.segments = segments;
    }

    /// When the next-episode source lookup should start (30 s before the card is due).
    pub fn next_cue_ms(&self, duration: Option<i64>) -> Option<i64> {
        if !self.has_next {
            return None;
        }
        let length = duration?;
        let mut cue = length - TAIL_MS;
        for segment in &self.segments {
            if segment.kind != SegmentKind::Credits {
                continue;
            }
            let to_the_end = match segment.end_ms {
                None => true,
                Some(end) => end >= length - STORY_AFTER_MS,
            };
            if to_the_end {
                cue = cue.min(segment.start_ms);
            }
        }
        Some(cue)
    }

    fn due_at(&self, pos: i64, duration: Option<i64>) -> Option<Offer> {
        let to_the_end = |end: Option<i64>| match (end, duration) {
            (None, _) => true,
            (Some(end), Some(length)) => end >= length - STORY_AFTER_MS,
            (Some(_), None) => false,
        };
        for s in &self.segments {
            if pos < s.start_ms || s.end_ms.is_some_and(|end| pos >= end) {
                continue;
            }
            if s.kind == SegmentKind::Credits && to_the_end(s.end_ms) {
                return self.has_next.then_some(Offer::Next);
            }
            if let Some(to_ms) = s.end_ms {
                return Some(Offer::Skip {
                    kind: s.kind,
                    to_ms,
                });
            }
        }
        let tail = duration.is_some_and(|length| pos >= length - TAIL_MS);
        (tail && self.has_next).then_some(Offer::Next)
    }

    /// Returns true when the picture must be redrawn.
    pub fn tick(&mut self, now: Now) -> bool {
        let before = (self.due, self.shown_at.is_some(), self.lit_at.is_some());
        let due = self.due_at(now.pos_ms, now.duration_ms);
        if due != self.due {
            self.due = due;
            self.settle_from = None;
            self.shown_at = None;
            self.spent = false;
            self.refused = false;
        }
        let left = match (due, now.duration_ms) {
            (Some(Offer::Skip { to_ms, .. }), _) => to_ms - now.pos_ms,
            (Some(Offer::Next), Some(length)) => length - now.pos_ms,
            _ => i64::MAX,
        };
        let next = due == Some(Offer::Next);
        let has_source = now.lookup != Lookup::Missing;
        if due.is_none() || now.open {
            self.shown_at = None;
            self.spent |= now.open;
            self.settle_from = None;
        } else if let Some(shown) = self.shown_at {
            let stays = next && has_source && left <= STAY_MS;
            if !stays && now.at.duration_since(shown) >= OFFER {
                self.shown_at = None;
                self.spent = true;
            }
        } else if now.busy {
            self.settle_from = None;
        } else {
            let settled = *self.settle_from.get_or_insert(now.at);
            let counting = next && has_source && self.advance && left <= COUNTDOWN_MS;
            let fresh = !self.spent && left >= MIN_LEFT_MS;
            if !self.refused && (fresh || counting) && now.at.duration_since(settled) >= SETTLE {
                self.shown_at = Some(now.at);
            }
        }
        self.announced |= next && (self.shown_at.is_some() || now.open);
        let lit = self.shown_at.is_some() && (!next || now.lookup == Lookup::Ready);
        self.lit_at = lit.then(|| self.lit_at.unwrap_or(now.at));
        before != (self.due, self.shown_at.is_some(), self.lit_at.is_some())
    }

    /// What there is to offer, for the open controls. `shown` says if it is up without them.
    pub fn due(&self) -> Option<Offer> {
        self.due
    }

    pub fn shown(&self) -> bool {
        self.shown_at.is_some()
    }

    pub fn lit(&self) -> bool {
        self.lit_at.is_some()
    }

    /// OK with the controls hidden. `None`: OK pauses, as always.
    pub fn ok(&mut self, at: Instant) -> Option<Offer> {
        let lit = self.lit_at?;
        if at.duration_since(lit) < OK_GUARD {
            return None;
        }
        self.spend();
        self.due
    }

    /// Back with the controls hidden. True when it closed the prompt.
    pub fn back(&mut self) -> bool {
        let was = self.shown();
        self.refused |= was;
        self.spend();
        was
    }

    /// An arrow, Rewind or Fast forward: they are finding their own place.
    pub fn spend(&mut self) {
        self.spent = true;
        self.shown_at = None;
        self.lit_at = None;
    }

    /// Whether the true end of the file starts the next episode.
    pub fn advances(&self) -> bool {
        self.advance && self.has_next && self.announced && !self.refused
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEN: i64 = 47 * 60_000;

    struct Sim {
        p: Prompts,
        t0: Instant,
        ms: u64,
        pos: i64,
        open: bool,
        busy: bool,
        lookup: Lookup,
    }

    impl Sim {
        fn new(segments: Vec<Segment>, next: bool, pos: i64) -> Self {
            Self {
                p: Prompts::new(segments, next, true),
                t0: Instant::now(),
                ms: 0,
                pos,
                open: false,
                busy: false,
                lookup: Lookup::Ready,
            }
        }
        fn at(&self) -> Instant {
            self.t0 + Duration::from_millis(self.ms)
        }
        fn step(&mut self) {
            let now = Now {
                at: self.at(),
                pos_ms: self.pos,
                duration_ms: Some(LEN),
                open: self.open,
                busy: self.busy,
                lookup: self.lookup,
            };
            self.p.tick(now);
        }
        /// Play for `ms`, ticking every 100 ms.
        fn play(&mut self, ms: u64) {
            for _ in 0..ms / 100 {
                self.step();
                self.ms += 100;
                self.pos += 100;
            }
            self.step();
        }
    }

    fn intro() -> Vec<Segment> {
        vec![Segment {
            kind: SegmentKind::Intro,
            start_ms: 45_000,
            end_ms: Some(115_000),
        }]
    }

    fn credits(start_ms: i64, end_ms: Option<i64>) -> Vec<Segment> {
        vec![Segment {
            kind: SegmentKind::Credits,
            start_ms,
            end_ms,
        }]
    }

    #[test]
    fn offered_after_a_second_for_eight() {
        let mut s = Sim::new(intro(), false, 44_000);
        s.play(1_500);
        assert!(!s.p.shown());
        s.play(1_000);
        assert!(s.p.shown() && s.p.lit());
        s.play(8_200);
        assert!(!s.p.shown() && s.p.due().is_some());
        s.play(20_000);
        assert!(!s.p.shown());
    }

    #[test]
    fn ok_is_a_pause_for_the_first_half_second() {
        let mut s = Sim::new(intro(), false, 45_000);
        s.play(1_000);
        assert!(s.p.shown());
        assert_eq!(s.p.ok(s.at()), None);
        s.play(600);
        assert_eq!(
            s.p.ok(s.at()),
            Some(Offer::Skip {
                kind: SegmentKind::Intro,
                to_ms: 115_000
            })
        );
        s.pos = 113_500;
        s.play(1_400);
        assert!(!s.p.shown());
        assert_eq!(s.p.ok(s.at()), None);
    }

    #[test]
    fn going_back_in_from_outside_offers_again() {
        let mut s = Sim::new(intro(), false, 45_000);
        s.play(2_000);
        assert!(s.p.back());
        s.play(2_000);
        assert!(!s.p.shown());
        s.pos = 116_000;
        s.play(500);
        s.pos = 50_000;
        s.play(1_500);
        assert!(s.p.shown());
    }

    #[test]
    fn controls_use_up_the_offer_and_a_jump_only_delays_it() {
        let mut s = Sim::new(intro(), false, 45_000);
        s.busy = true;
        s.play(3_000);
        assert!(!s.p.shown());
        s.busy = false;
        s.play(1_000);
        assert!(s.p.shown());
        s.open = true;
        s.play(300);
        assert!(!s.p.shown() && s.p.due().is_some());
        s.open = false;
        s.play(3_000);
        assert!(!s.p.shown());
    }

    #[test]
    fn never_offered_for_the_last_moments() {
        let mut s = Sim::new(intro(), false, 111_000);
        s.play(5_000);
        assert!(!s.p.shown());
    }

    #[test]
    fn next_episode_shows_leaves_and_returns_to_count_down() {
        let mut s = Sim::new(credits(LEN - 60_000, None), true, LEN - 60_000);
        s.play(2_000);
        assert!(s.p.shown() && s.p.due() == Some(Offer::Next));
        s.play(10_000);
        assert!(!s.p.shown());
        s.pos = LEN - 10_000;
        s.play(1_200);
        assert!(s.p.shown() && s.p.advances());
    }

    #[test]
    fn back_on_the_card_means_no_next_episode() {
        let mut s = Sim::new(credits(LEN - 60_000, None), true, LEN - 60_000);
        s.play(2_000);
        assert!(s.p.back());
        s.pos = LEN - 9_000;
        s.play(8_000);
        assert!(!s.p.shown() && !s.p.advances());
    }

    #[test]
    fn a_scene_after_the_credits_is_never_skipped_for_the_next_episode() {
        let mut s = Sim::new(
            credits(LEN - 200_000, Some(LEN - 90_000)),
            true,
            LEN - 200_000,
        );
        s.play(2_000);
        assert_eq!(
            s.p.due(),
            Some(Offer::Skip {
                kind: SegmentKind::Credits,
                to_ms: LEN - 90_000
            })
        );
        s.pos = LEN - 60_000;
        s.play(500);
        assert_eq!(s.p.due(), None);
        s.pos = LEN - 20_000;
        s.play(1_500);
        assert!(s.p.shown() && s.p.due() == Some(Offer::Next));
        s.play(15_000);
        assert!(s.p.shown());
    }

    #[test]
    fn nothing_next_and_nothing_after_draws_nothing() {
        let mut s = Sim::new(credits(LEN - 60_000, None), false, LEN - 60_000);
        s.play(50_000);
        assert!(!s.p.shown() && s.p.due().is_none() && !s.p.advances());
    }

    #[test]
    fn a_card_without_a_source_is_not_lit_and_ok_pauses() {
        let mut s = Sim::new(credits(LEN - 60_000, None), true, LEN - 60_000);
        s.lookup = Lookup::Finding;
        s.play(3_000);
        assert!(s.p.shown() && !s.p.lit());
        assert_eq!(s.p.ok(s.at()), None);
        s.lookup = Lookup::Ready;
        s.play(200);
        assert!(s.p.lit());
        assert_eq!(s.p.ok(s.at()), None);
        s.play(600);
        assert_eq!(s.p.ok(s.at()), Some(Offer::Next));
    }

    #[test]
    fn no_source_shows_once_and_never_counts_down() {
        let mut s = Sim::new(credits(LEN - 60_000, None), true, LEN - 60_000);
        s.lookup = Lookup::Missing;
        s.play(2_000);
        assert!(s.p.shown() && !s.p.lit());
        s.play(8_000);
        assert!(!s.p.shown());
        s.pos = LEN - 10_000;
        s.play(5_000);
        assert!(!s.p.shown());
    }

    #[test]
    fn segments_that_arrive_late_still_count() {
        let mut s = Sim::new(Vec::new(), false, 50_000);
        s.play(3_000);
        assert!(!s.p.shown());
        s.p.set_segments(intro());
        s.play(1_200);
        assert!(s.p.shown());
    }
}
