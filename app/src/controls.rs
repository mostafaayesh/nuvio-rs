//! Playback controls v4: minimal, content-first controls and Stats for nerds.
//! Design: docs/PLAYBACK-CONTROLS-V4.md. Drawn on the app surface above the Starfish video plane.

use std::time::{Duration, Instant};

use crate::input::{KeyState, RemoteKey};
use nuvio_play_uri::uriprobe_drive::{
    ActiveAudio, AudioTrack, ControlState, SubtitleTrack, UriSession, VideoStats,
};

use crate::skip::{Lookup, NextEpisode, Now, Offer, Prompts, Segment};
use crate::torbox_ui::{NowPlaying, StreamFacts};

const IDLE_PLAYING_LINE: Duration = Duration::from_secs(3);
const IDLE_PLAYING_OPTION: Duration = Duration::from_secs(5);
const RESUME_VISIBLE: Duration = Duration::from_millis(1500);
const IDLE_PAUSED: Duration = Duration::from_secs(5);
const NOTE_TIME: Duration = Duration::from_secs(3);
const STOP_ARM_TIME: Duration = Duration::from_millis(2500);
const SEEK_TAP_WAIT: Duration = Duration::from_millis(500);
const SEEK_HOLD_WAIT: Duration = Duration::from_secs(1);
const SEEK_LAND_GRACE: Duration = Duration::from_secs(3);
const SEEK_CHIP_AFTER_LAND: Duration = Duration::from_millis(800);
/// Back does nothing for this long after any picker, jump, stats or control surface closes.
pub const BACK_GUARD: Duration = Duration::from_millis(600);

/// Focus order: the line, then the three options. Controls always open on the line.
pub const FOCUS_LINE: usize = 0;
pub const FOCUS_AUDIO: usize = 1;
pub const FOCUS_SUBTITLES: usize = 2;
pub const FOCUS_STATS: usize = 3;
pub const FOCUS_PROMPT: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrackKind {
    Audio,
    Subtitles,
}

#[derive(Clone, Copy, Debug)]
struct PickerState {
    kind: TrackKind,
    focus: usize,
    top: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Hidden,
    Controls,
    Rest,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatsMode {
    Off,
    Short,
    Full,
}

impl StatsMode {
    fn next(self) -> Self {
        match self {
            Self::Off => Self::Short,
            Self::Short => Self::Full,
            Self::Full => Self::Off,
        }
    }
}

/// One skip/scrub gesture. Taps add up; ticks send once after the gesture settles.
#[derive(Clone, Debug)]
struct SeekState {
    origin: i64,
    target: i64,
    last_step: Instant,
    held: bool,
    sent: Option<Instant>,
    landed: Option<Instant>,
    /// Prompt skip: show the chip but keep the line hidden.
    quiet: bool,
}

/// The skip chip view while a seek gesture is active.
#[derive(Clone, Copy, Debug)]
pub struct SeekView {
    pub delta_ms: i64,
    pub target_ms: i64,
    pub waiting: bool,
    pub show_line: bool,
}

/// The skip intro / next episode prompt shown over the picture for this frame.
#[derive(Clone, Copy, Debug)]
pub struct PromptView<'a> {
    pub offer: Offer,
    pub lit: bool,
    pub lookup: Lookup,
    pub seconds_left: Option<i64>,
    pub next: Option<&'a NextEpisode>,
    pub alpha: f32,
}

/// Everything the overlay painter reads for one frame.
pub struct ControlsView<'a> {
    pub mode: Mode,
    /// Smoke-UI opacity (0..1); 120 ms in / 160 ms out, reversed from the current value.
    pub alpha: f32,
    pub stats: StatsMode,
    pub paused: bool,
    pub focus: usize,
    pub title: &'a str,
    pub facts: &'a str,
    pub starting: bool,
    pub loading: bool,
    pub hdr: bool,
    /// Centre message: refusal, note, or "Back again to stop".
    pub notice: Option<&'a str>,
    pub notice_alert: bool,
    pub audio_tracks: &'a [AudioTrack],
    pub active_audio: Option<&'a ActiveAudio>,
    pub subtitle_tracks: &'a [SubtitleTrack],
    pub selected_audio: Option<usize>,
    pub selected_subtitle: Option<usize>,
    pub subtitles_enabled: bool,
    /// `(kind, focused row, first visible row)` of the open track list.
    pub picker: Option<(TrackKind, usize, usize)>,
    pub elapsed_ms: Option<i64>,
    pub reported_ms: Option<i64>,
    pub duration_ms: Option<i64>,
    pub buffered_end_ms: Option<i64>,
    pub buffer_percent: Option<i64>,
    pub seek: Option<SeekView>,
    pub anim_ms: u32,
    pub video: Option<&'a VideoStats>,
    pub instant_bitrate_bps: Option<u64>,
    pub total_bitrate_bps: Option<u64>,
    pub buffering_count: u32,
    pub buffering_ms: u64,
    pub session_elapsed_ms: u64,
    pub source: Option<&'a StreamFacts>,
    pub link_host: Option<&'a str>,
    pub link_format: Option<&'a str>,
    pub prompt: Option<PromptView<'a>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Held {
    key: RemoteKey,
    started: Instant,
    next_repeat: Instant,
}

struct Fade {
    alpha: f32,
    from: f32,
    target: f32,
    started: Option<Instant>,
    ms: u32,
}

impl Fade {
    const fn new() -> Self {
        Self {
            alpha: 0.0,
            from: 0.0,
            target: 0.0,
            started: None,
            ms: 1,
        }
    }

    fn ramp(&mut self, target: f32, ms: u32, now: Instant) {
        let same_target = (self.target - target).abs() < f32::EPSILON;
        if same_target && (self.started.is_some() || (self.alpha - target).abs() < f32::EPSILON) {
            return;
        }
        self.from = self.alpha;
        self.target = target;
        self.ms = ms.max(1);
        self.started = Some(now);
    }

    fn snap(&mut self, value: f32) {
        self.alpha = value;
        self.from = value;
        self.target = value;
        self.started = None;
    }

    fn step(&mut self, now: Instant) -> bool {
        let Some(start) = self.started else {
            return false;
        };
        let t = (now.duration_since(start).as_millis() as f32 / self.ms as f32).clamp(0.0, 1.0);
        self.alpha = self.from + (self.target - self.from) * crate::motion::out_cubic(t);
        if t >= 1.0 {
            self.alpha = self.target;
            self.started = None;
        }
        true
    }

    fn active(&self) -> bool {
        self.started.is_some()
    }
}

pub struct Overlay {
    pub info: NowPlaying,
    mode: Mode,
    visual_mode: Mode,
    fade: Fade,
    pub focus: usize,
    last_key_focus: usize,
    pub paused: bool,
    stats: StatsMode,
    last_activity: Instant,
    resumed_at: Option<Instant>,
    last_key_down: Option<(RemoteKey, Instant)>,
    back_held: bool,
    held: Option<Held>,
    seek: Option<SeekState>,
    note: Option<(String, Instant, bool)>,
    stop_armed: Option<Instant>,
    picker: Option<PickerState>,
    started: Instant,
    first_position_at: Option<Instant>,
    loading_since: Option<Instant>,
    loading_visible: bool,
    dirty: bool,
    drawn_any: bool,
    drawn_sec: Option<i64>,
    closed_at: Option<Instant>,
    duration_now: Option<i64>,
    dot_step: u8,
    prompts: Prompts,
    prompt_fade: Fade,
    prompt_offer: Option<Offer>,
    prompt_secs: Option<i64>,
    next: Option<NextEpisode>,
    lookup: Lookup,
    next_chosen: bool,
    touched: bool,
    auto_subtitle_done: bool,
}

impl Overlay {
    /// Opening starts clean: no controls, no stats, waiting for the picture.
    pub fn new(info: NowPlaying) -> Self {
        let now = Instant::now();
        let next = info.next_episode.clone();
        let prompts = Prompts::new(Vec::new(), next.is_some(), info.advance_next);
        Self {
            info,
            mode: Mode::Hidden,
            visual_mode: Mode::Hidden,
            fade: Fade::new(),
            focus: FOCUS_LINE,
            last_key_focus: FOCUS_AUDIO,
            paused: false,
            stats: StatsMode::Off,
            last_activity: now,
            resumed_at: None,
            last_key_down: None,
            back_held: false,
            held: None,
            seek: None,
            note: None,
            stop_armed: None,
            picker: None,
            started: now,
            first_position_at: None,
            loading_since: None,
            loading_visible: false,
            dirty: true,
            drawn_any: false,
            drawn_sec: None,
            closed_at: None,
            duration_now: None,
            dot_step: 0,
            prompts,
            prompt_fade: Fade::new(),
            prompt_offer: None,
            prompt_secs: None,
            next,
            lookup: Lookup::Finding,
            next_chosen: false,
            touched: false,
            auto_subtitle_done: false,
        }
    }

    /// Pick the first subtitle track matching the preferred language once tracks arrive.
    pub fn auto_subtitle(&mut self, ctrl: &ControlState, session: &mut UriSession<()>) {
        if self.auto_subtitle_done || ctrl.subtitle_tracks.is_empty() {
            return;
        }
        self.auto_subtitle_done = true;
        let want = crate::prefs::subtitle_language();
        if want.is_empty() {
            return;
        }
        let Some(index) = ctrl.subtitle_tracks.iter().position(|track| {
            crate::prefs::language_matches(track.language.as_deref(), &want)
                || crate::prefs::language_matches(track.title.as_deref(), &want)
        }) else {
            return;
        };
        if ctrl.subtitles_enabled && ctrl.selected_subtitle == Some(index) {
            return;
        }
        if session.request_select_subtitle(Some(index)).is_ok() {
            self.set_note(
                format!("Subtitles: {}", subtitle_language_label(&want)),
                false,
                Instant::now(),
                NOTE_TIME,
            );
        }
    }

    pub fn set_segments(&mut self, segments: Vec<Segment>) {
        self.prompts.set_segments(segments);
        self.dirty = true;
    }

    pub fn set_lookup(&mut self, lookup: Lookup) {
        if self.lookup != lookup {
            self.lookup = lookup;
            self.dirty = true;
        }
    }

    /// Start the next-episode source lookup 30 s before the card is due.
    pub fn next_lookup_due(&self, ctrl: &ControlState) -> bool {
        if self.next.is_none() {
            return false;
        }
        let Some(pos) = self.real_position(ctrl) else {
            return false;
        };
        let duration = ctrl.duration_ms.or(self.info.duration_ms);
        self.prompts
            .next_cue_ms(duration)
            .is_some_and(|cue| pos >= cue - 30_000)
    }

    pub fn end_state(&self, eos: bool) -> crate::torbox_ui::PlayEnd {
        use crate::torbox_ui::PlayEnd;
        if self.next_chosen {
            PlayEnd::Next { by_itself: false }
        } else if eos {
            if self.prompts.advances() {
                PlayEnd::Next { by_itself: true }
            } else {
                PlayEnd::Ended
            }
        } else {
            PlayEnd::Stopped
        }
    }

    pub fn touched(&self) -> bool {
        self.touched
    }

    #[allow(dead_code)]
    pub fn is_hidden(&self) -> bool {
        self.mode == Mode::Hidden
    }

    fn starting(&self) -> bool {
        self.first_position_at.is_none()
    }

    fn real_position(&self, ctrl: &ControlState) -> Option<i64> {
        ctrl.reported_position_ms
            .or(ctrl.position_ms)
            .map(|v| v.max(0))
    }

    fn limit_ms(&self) -> Option<i64> {
        self.duration_now
            .or(self.info.duration_ms)
            .filter(|d| *d > 0)
            .map(|d| (d - 1000).max(0))
    }

    fn prompt_ready(&self) -> bool {
        match self.prompts.due() {
            Some(Offer::Skip { .. }) => true,
            Some(Offer::Next) => self.lookup == Lookup::Ready,
            None => false,
        }
    }

    fn controls_prompt_visible(&self) -> bool {
        self.mode == Mode::Controls && self.picker.is_none() && self.prompts.due().is_some()
    }

    /// Take the offered prompt: a skip starts a quiet seek, a next episode stops this session.
    /// Returns true when playback should stop.
    fn take_offer(
        &mut self,
        offer: Offer,
        ctrl: &ControlState,
        session: &mut UriSession<()>,
        now: Instant,
        close_controls: bool,
    ) -> bool {
        self.prompts.spend();
        if close_controls {
            self.hide_controls(now, false);
        }
        match offer {
            Offer::Skip { to_ms, .. } => {
                let origin = self.real_position(ctrl).unwrap_or(0).max(0);
                self.seek = Some(SeekState {
                    origin,
                    target: to_ms,
                    last_step: now,
                    held: false,
                    sent: None,
                    landed: None,
                    quiet: true,
                });
                self.send_seek_now(session, now);
                false
            }
            Offer::Next => {
                self.next_chosen = true;
                true
            }
        }
    }

    fn set_note(&mut self, text: impl Into<String>, alert: bool, now: Instant, time: Duration) {
        self.note = Some((text.into(), now + time, alert));
        self.dirty = true;
    }

    fn clear_stop_armed(&mut self) {
        if self.stop_armed.take().is_some() {
            if self
                .note
                .as_ref()
                .is_some_and(|(text, _, _)| text == "Back again to stop")
            {
                self.note = None;
            }
            self.dirty = true;
        }
    }

    fn show_controls(&mut self, now: Instant, focus_line: bool) {
        self.mode = Mode::Controls;
        self.visual_mode = Mode::Controls;
        self.fade.ramp(1.0, Self::controls_fade_ms(120), now);
        if focus_line {
            self.focus = FOCUS_LINE;
        } else if self.focus == FOCUS_LINE {
            self.focus = self.last_key_focus.min(FOCUS_STATS);
        }
        self.last_activity = now;
        self.dirty = true;
    }

    fn hide_controls(&mut self, now: Instant, rest: bool) {
        self.closed_at = Some(now);
        self.resumed_at = None;
        self.dirty = true;
        if rest {
            self.mode = Mode::Rest;
            self.visual_mode = Mode::Rest;
            self.fade.snap(1.0);
        } else {
            self.mode = Mode::Hidden;
            if self.visual_mode != Mode::Hidden && self.fade.alpha > 0.0 {
                self.fade.ramp(0.0, Self::controls_fade_ms(160), now);
            } else {
                self.visual_mode = Mode::Hidden;
                self.fade.snap(0.0);
            }
        }
    }

    /// True while the fade should get fast ticks (reduced swap sleep on the TV).
    pub fn animating(&self) -> bool {
        self.fade.active()
    }

    fn controls_fade_ms(normal: u32) -> u32 {
        if crate::prefs::motion_mode().reduced() {
            normal.min(100)
        } else {
            normal
        }
    }

    fn seek_step(&mut self, ctrl: &ControlState, delta_ms: i64, now: Instant, held: bool) {
        let limit = self.limit_ms();
        let clamp = |value: i64| value.max(0).min(limit.unwrap_or(i64::MAX / 4));
        if let Some(seek) = self.seek.as_mut() {
            if seek.sent.is_some() || seek.landed.is_some() {
                seek.sent = None;
                seek.landed = None;
            }
            seek.target = clamp(seek.target.saturating_add(delta_ms));
            seek.last_step = now;
            if held {
                seek.held = true;
            }
        } else {
            let base = self.real_position(ctrl).unwrap_or(0).max(0);
            let origin = clamp(base);
            let target = clamp(origin.saturating_add(delta_ms));
            self.seek = Some(SeekState {
                origin,
                target,
                last_step: now,
                held,
                sent: None,
                landed: None,
                quiet: false,
            });
            self.prompts.spend();
        }
        self.last_activity = now;
        self.dirty = true;
    }

    fn seek_active_on_line(&self) -> bool {
        self.seek.is_some()
    }

    fn send_seek_now(&mut self, session: &mut UriSession<()>, now: Instant) {
        let Some(target) = self.seek.as_ref().map(|seek| seek.target) else {
            return;
        };
        if self
            .seek
            .as_ref()
            .is_some_and(|seek| seek.sent.is_some() || seek.landed.is_some())
        {
            return;
        }
        match session.request_seek(target) {
            Ok(()) => {
                if let Some(seek) = self.seek.as_mut() {
                    seek.sent = Some(now);
                }
                self.dirty = true;
            }
            Err(_) => {
                self.seek = None;
                self.closed_at = Some(now);
                self.set_note("Couldn't jump", true, now, NOTE_TIME);
            }
        }
    }

    fn cancel_seek(&mut self, now: Instant) {
        if self.seek.take().is_some() {
            self.closed_at = Some(now);
            self.dirty = true;
        }
    }

    fn toggle_pause(&mut self, session: &mut UriSession<()>, now: Instant) {
        let want_pause = !self.paused;
        let result = if want_pause {
            session.request_pause()
        } else {
            session.request_play()
        };
        match result {
            Ok(()) => {
                self.paused = want_pause;
                self.stop_armed = None;
                if want_pause {
                    self.resumed_at = None;
                } else {
                    self.resumed_at = Some(now);
                }
                self.last_activity = now;
            }
            Err(_) => {
                self.set_note(
                    if want_pause {
                        "Couldn't pause"
                    } else {
                        "Couldn't play"
                    },
                    true,
                    now,
                    NOTE_TIME,
                );
            }
        }
        self.dirty = true;
    }

    fn explicit_pause(&mut self, paused: bool, session: &mut UriSession<()>, now: Instant) {
        if self.paused == paused {
            self.show_controls(now, true);
            return;
        }
        let result = if paused {
            session.request_pause()
        } else {
            session.request_play()
        };
        if result.is_ok() {
            self.paused = paused;
            self.stop_armed = None;
            if paused {
                self.resumed_at = None;
            } else {
                self.resumed_at = Some(now);
            }
        } else {
            self.set_note(
                if paused {
                    "Couldn't pause"
                } else {
                    "Couldn't play"
                },
                true,
                now,
                NOTE_TIME,
            );
        }
        self.show_controls(now, true);
    }

    fn cycle_stats(&mut self, now: Instant) {
        self.stats = self.stats.next();
        self.last_activity = now;
        self.dirty = true;
    }

    fn track_available(&self, kind: TrackKind, ctrl: &ControlState) -> bool {
        match kind {
            TrackKind::Audio => !ctrl.audio_tracks.is_empty(),
            TrackKind::Subtitles => !ctrl.subtitle_tracks.is_empty(),
        }
    }

    fn open_picker(&mut self, kind: TrackKind, ctrl: &ControlState, now: Instant) {
        if !self.track_available(kind, ctrl) {
            let msg = match kind {
                TrackKind::Audio => "No other audio",
                TrackKind::Subtitles => "No subtitles in this stream",
            };
            self.set_note(msg, false, now, NOTE_TIME);
            return;
        }
        let focus = match kind {
            TrackKind::Audio => ctrl
                .selected_audio
                .unwrap_or(0)
                .min(ctrl.audio_tracks.len().saturating_sub(1)),
            TrackKind::Subtitles => {
                let current = if ctrl.subtitles_enabled {
                    ctrl.selected_subtitle.map(|i| i + 1).unwrap_or(0)
                } else {
                    0
                };
                current.min(ctrl.subtitle_tracks.len())
            }
        };
        self.picker = Some(PickerState {
            kind,
            focus,
            top: focus.saturating_sub(2),
        });
        self.focus = match kind {
            TrackKind::Audio => FOCUS_AUDIO,
            TrackKind::Subtitles => FOCUS_SUBTITLES,
        };
        self.last_key_focus = self.focus;
        self.mode = Mode::Controls;
        self.last_activity = now;
        self.dirty = true;
    }

    fn picker_rows(&self, ctrl: &ControlState) -> usize {
        match self.picker.as_ref().map(|p| p.kind) {
            Some(TrackKind::Audio) => ctrl.audio_tracks.len(),
            Some(TrackKind::Subtitles) => ctrl.subtitle_tracks.len() + 1,
            None => 0,
        }
    }

    fn close_picker(&mut self, now: Instant) {
        if self.picker.take().is_some() {
            self.closed_at = Some(now);
            self.last_activity = now;
            self.dirty = true;
        }
    }

    fn picker_apply(
        &mut self,
        picker: PickerState,
        ctrl: &ControlState,
        session: &mut UriSession<()>,
        now: Instant,
    ) {
        match picker.kind {
            TrackKind::Audio => {
                if session.request_select_audio(picker.focus).is_err() {
                    self.set_note("Couldn't change audio", true, now, NOTE_TIME);
                }
            }
            TrackKind::Subtitles => {
                let choice = if picker.focus == 0 {
                    None
                } else {
                    Some(picker.focus - 1)
                };
                if session.request_select_subtitle(choice).is_err() {
                    self.set_note("Couldn't change subtitles", true, now, NOTE_TIME);
                }
            }
        }
        let _ = ctrl;
        self.picker = None;
        self.closed_at = Some(now);
        self.last_activity = now;
        self.dirty = true;
    }

    /// Back closes one thing at a time; stopping needs a second Back within 2.5 s.
    fn back_step(&mut self, ctrl: &ControlState, now: Instant) -> bool {
        if self
            .closed_at
            .is_some_and(|at| now.duration_since(at) < BACK_GUARD)
        {
            return false;
        }
        if self
            .stop_armed
            .is_some_and(|at| now.duration_since(at) <= STOP_ARM_TIME)
        {
            self.stop_armed = None;
            return true;
        }
        // 1. Track list, or cancel an unsent jump.
        if self.picker.is_some() {
            self.close_picker(now);
            return false;
        }
        if self
            .seek
            .as_ref()
            .is_some_and(|seek| seek.sent.is_none() && seek.landed.is_none())
        {
            self.cancel_seek(now);
            return false;
        }
        // 2. Dismiss the hidden prompt, if one is showing.
        if self.mode == Mode::Hidden {
            let was_next = self.prompts.due() == Some(Offer::Next);
            let would_advance = self.prompts.advances();
            if self.prompts.back() {
                if was_next && would_advance {
                    self.set_note("Will stop at the end", false, now, NOTE_TIME);
                }
                self.closed_at = Some(now);
                self.dirty = true;
                return false;
            }
        }
        // 3. Stats.
        if self.stats != StatsMode::Off {
            self.stats = StatsMode::Off;
            self.closed_at = Some(now);
            self.dirty = true;
            return false;
        }
        // 3. Controls, including the paused/settled Rest state: dismiss the surface first.
        if self.mode != Mode::Hidden {
            self.hide_controls(now, false);
            return false;
        }
        // 4. Arm the second Back.
        self.stop_armed = Some(now);
        self.note = Some(("Back again to stop".into(), now + STOP_ARM_TIME, false));
        self.dirty = true;
        let _ = ctrl;
        false
    }

    /// Handle one remote key. Returns true when playback should stop.
    #[expect(
        clippy::cognitive_complexity,
        clippy::too_many_lines,
        reason = "legacy draw/handler function; split tracked in docs/QUALITY-BASELINE.md"
    )]
    pub fn on_key(
        &mut self,
        key: RemoteKey,
        state: KeyState,
        session: &mut UriSession<()>,
        now: Instant,
    ) -> bool {
        if key == RemoteKey::Back {
            if state == KeyState::Released {
                self.back_held = false;
                return false;
            }
            if state == KeyState::Pressed && self.back_held {
                return false;
            }
            if state == KeyState::Pressed {
                self.back_held = true;
            }
        }
        if state != KeyState::Pressed {
            if self.held.is_some_and(|held| held.key == key) {
                self.held = None;
            }
            self.last_key_down = None;
            return false;
        }
        self.last_key_down = Some((key, now));
        self.dirty = true;
        self.touched = true;

        let ctrl = session.control_state();
        self.duration_now = ctrl.duration_ms.or(self.info.duration_ms);
        if ctrl.paused != self.paused {
            self.paused = ctrl.paused;
        }

        // Back closes one thing at a time. Stop always stops.
        if key == RemoteKey::Back {
            if self.starting() {
                return true;
            }
            return self.back_step(&ctrl, now);
        }
        if key == RemoteKey::Stop {
            self.clear_stop_armed();
            return true;
        }
        if key == RemoteKey::Info {
            self.clear_stop_armed();
            self.cycle_stats(now);
            return false;
        }
        if self.starting() {
            // Only Back, Stop and Info work while Starting.
            return false;
        }
        self.clear_stop_armed();

        // Track list owns the arrows and OK.
        if let Some(mut picker) = self.picker {
            match key {
                RemoteKey::Up => {
                    if picker.focus > 0 {
                        picker.focus -= 1;
                    }
                }
                RemoteKey::Down => {
                    let rows = self.picker_rows(&ctrl);
                    if picker.focus + 1 < rows {
                        picker.focus += 1;
                    }
                }
                RemoteKey::Ok => {
                    self.picker_apply(picker, &ctrl, session, now);
                    return false;
                }
                RemoteKey::Audio => {
                    self.open_picker(TrackKind::Audio, &ctrl, now);
                    return false;
                }
                RemoteKey::Subtitles => {
                    self.open_picker(TrackKind::Subtitles, &ctrl, now);
                    return false;
                }
                _ => {}
            }
            const VISIBLE: usize = 5;
            if picker.focus < picker.top {
                picker.top = picker.focus;
            } else if picker.focus >= picker.top + VISIBLE {
                picker.top = picker.focus + 1 - VISIBLE;
            }
            self.picker = Some(picker);
            self.last_activity = now;
            self.dirty = true;
            return false;
        }

        // Rest acts like Hidden for every key.
        if self.mode == Mode::Rest {
            self.mode = Mode::Hidden;
        }

        // Rewind/FastForward always skip 30 s and bring focus to the line when controls are open.
        let is_tap = matches!(key, RemoteKey::Left | RemoteKey::Right);
        if self.mode == Mode::Hidden {
            match key {
                RemoteKey::Left => {
                    self.seek_step(&ctrl, -10_000, now, false);
                    self.held = Some(Held {
                        key,
                        started: now,
                        next_repeat: now + Duration::from_millis(420),
                    });
                }
                RemoteKey::Right => {
                    self.seek_step(&ctrl, 10_000, now, false);
                    self.held = Some(Held {
                        key,
                        started: now,
                        next_repeat: now + Duration::from_millis(420),
                    });
                }
                RemoteKey::Rewind => {
                    self.seek_step(&ctrl, -30_000, now, false);
                    self.held = Some(Held {
                        key,
                        started: now,
                        next_repeat: now + Duration::from_millis(420),
                    });
                }
                RemoteKey::FastForward => {
                    self.seek_step(&ctrl, 30_000, now, false);
                    self.held = Some(Held {
                        key,
                        started: now,
                        next_repeat: now + Duration::from_millis(420),
                    });
                }
                RemoteKey::Audio => {
                    self.open_picker(TrackKind::Audio, &ctrl, now);
                }
                RemoteKey::Subtitles => {
                    self.open_picker(TrackKind::Subtitles, &ctrl, now);
                }
                RemoteKey::Ok => {
                    if let Some(offer) = self.prompts.ok(now) {
                        return self.take_offer(offer, &ctrl, session, now, false);
                    }
                    self.show_controls(now, true);
                    self.toggle_pause(session, now);
                }
                RemoteKey::Up | RemoteKey::Down => self.show_controls(now, true),
                RemoteKey::PlayPause => {
                    self.show_controls(now, true);
                    self.toggle_pause(session, now);
                }
                RemoteKey::Play => self.explicit_pause(false, session, now),
                RemoteKey::Pause => self.explicit_pause(true, session, now),
                _ => self.show_controls(now, true),
            }
            return false;
        }

        // Controls are open. If a skip gesture is in flight, OK sends it now; Up/Down
        // sends it and keeps the controls open.
        if self.seek_active_on_line() {
            match key {
                RemoteKey::Ok => {
                    self.send_seek_now(session, now);
                    return false;
                }
                RemoteKey::Up | RemoteKey::Down => {
                    self.send_seek_now(session, now);
                    self.show_controls(now, true);
                    return false;
                }
                RemoteKey::Left | RemoteKey::Right => {
                    self.focus = FOCUS_LINE;
                    let delta = if key == RemoteKey::Left {
                        -10_000
                    } else {
                        10_000
                    };
                    self.seek_step(&ctrl, delta, now, false);
                    self.held = Some(Held {
                        key,
                        started: now,
                        next_repeat: now + Duration::from_millis(420),
                    });
                    return false;
                }
                RemoteKey::Rewind | RemoteKey::FastForward => {
                    self.focus = FOCUS_LINE;
                    let delta = if key == RemoteKey::Rewind {
                        -30_000
                    } else {
                        30_000
                    };
                    self.seek_step(&ctrl, delta, now, false);
                    self.held = Some(Held {
                        key,
                        started: now,
                        next_repeat: now + Duration::from_millis(420),
                    });
                    return false;
                }
                _ => {}
            }
        }

        if self.focus == FOCUS_PROMPT {
            match key {
                RemoteKey::Ok => {
                    if let Some(offer) = self.prompts.due() {
                        if offer != Offer::Next || self.lookup == Lookup::Ready {
                            return self.take_offer(offer, &ctrl, session, now, true);
                        }
                    }
                }
                RemoteKey::Down => {
                    self.focus = FOCUS_LINE;
                    self.last_activity = now;
                    self.dirty = true;
                }
                _ => {}
            }
            if self.mode == Mode::Controls {
                self.last_activity = now;
            }
            return false;
        }

        if self.focus == FOCUS_LINE {
            match key {
                RemoteKey::Ok => self.toggle_pause(session, now),
                RemoteKey::Left => {
                    self.seek_step(&ctrl, -10_000, now, false);
                    self.held = Some(Held {
                        key,
                        started: now,
                        next_repeat: now + Duration::from_millis(420),
                    });
                }
                RemoteKey::Right => {
                    self.seek_step(&ctrl, 10_000, now, false);
                    self.held = Some(Held {
                        key,
                        started: now,
                        next_repeat: now + Duration::from_millis(420),
                    });
                }
                RemoteKey::Rewind => {
                    self.seek_step(&ctrl, -30_000, now, false);
                    self.held = Some(Held {
                        key,
                        started: now,
                        next_repeat: now + Duration::from_millis(420),
                    });
                }
                RemoteKey::FastForward => {
                    self.seek_step(&ctrl, 30_000, now, false);
                    self.held = Some(Held {
                        key,
                        started: now,
                        next_repeat: now + Duration::from_millis(420),
                    });
                }
                RemoteKey::Down => {
                    self.focus = self.last_key_focus.clamp(FOCUS_AUDIO, FOCUS_STATS);
                    self.last_activity = now;
                    self.dirty = true;
                }
                RemoteKey::Up => {
                    if self.prompt_ready() {
                        self.focus = FOCUS_PROMPT;
                        self.last_activity = now;
                        self.dirty = true;
                    }
                }
                RemoteKey::PlayPause => self.toggle_pause(session, now),
                RemoteKey::Play => self.explicit_pause(false, session, now),
                RemoteKey::Pause => self.explicit_pause(true, session, now),
                RemoteKey::Audio => self.open_picker(TrackKind::Audio, &ctrl, now),
                RemoteKey::Subtitles => self.open_picker(TrackKind::Subtitles, &ctrl, now),
                _ => {}
            }
        } else {
            match key {
                RemoteKey::Left if is_tap => {
                    self.focus = self.focus.saturating_sub(1).max(FOCUS_AUDIO);
                    self.last_key_focus = self.focus;
                    self.last_activity = now;
                    self.dirty = true;
                }
                RemoteKey::Right if is_tap => {
                    self.focus = (self.focus + 1).min(FOCUS_STATS);
                    self.last_key_focus = self.focus;
                    self.last_activity = now;
                    self.dirty = true;
                }
                RemoteKey::Up => {
                    self.focus = FOCUS_LINE;
                    self.last_activity = now;
                    self.dirty = true;
                }
                RemoteKey::Down => {}
                RemoteKey::Ok => match self.focus {
                    FOCUS_AUDIO => self.open_picker(TrackKind::Audio, &ctrl, now),
                    FOCUS_SUBTITLES => self.open_picker(TrackKind::Subtitles, &ctrl, now),
                    FOCUS_STATS => self.cycle_stats(now),
                    _ => {}
                },
                RemoteKey::Audio => self.open_picker(TrackKind::Audio, &ctrl, now),
                RemoteKey::Subtitles => self.open_picker(TrackKind::Subtitles, &ctrl, now),
                RemoteKey::Rewind => {
                    self.focus = FOCUS_LINE;
                    self.seek_step(&ctrl, -30_000, now, false);
                    self.held = Some(Held {
                        key,
                        started: now,
                        next_repeat: now + Duration::from_millis(420),
                    });
                }
                RemoteKey::FastForward => {
                    self.focus = FOCUS_LINE;
                    self.seek_step(&ctrl, 30_000, now, false);
                    self.held = Some(Held {
                        key,
                        started: now,
                        next_repeat: now + Duration::from_millis(420),
                    });
                }
                RemoteKey::PlayPause => self.toggle_pause(session, now),
                RemoteKey::Play => self.explicit_pause(false, session, now),
                RemoteKey::Pause => self.explicit_pause(true, session, now),
                _ => {}
            }
        }
        if self.mode == Mode::Controls {
            self.last_activity = now;
        }
        false
    }

    fn seek_repeat_step(&self, held_for: Duration) -> i64 {
        if held_for >= Duration::from_secs(3) {
            60_000
        } else if held_for >= Duration::from_millis(1500) {
            30_000
        } else {
            10_000
        }
    }

    /// Advance timers, send a settled skip, and decide what this tick commits.
    #[expect(
        clippy::cognitive_complexity,
        clippy::too_many_lines,
        reason = "legacy draw/handler function; split tracked in docs/QUALITY-BASELINE.md"
    )]
    pub fn tick(
        &mut self,
        now: Instant,
        ctrl: &ControlState,
        session: &mut UriSession<()>,
    ) -> Frame {
        self.duration_now = ctrl.duration_ms.or(self.info.duration_ms);
        if self.fade.active() {
            self.fade.step(now);
            if !self.fade.active() && self.mode == Mode::Hidden {
                self.visual_mode = Mode::Hidden;
            }
            self.dirty = true;
        }
        if ctrl.paused != self.paused {
            self.paused = ctrl.paused;
            if self.paused {
                self.resumed_at = None;
            }
            self.dirty = true;
        }
        if self.first_position_at.is_none() && ctrl.reported_position_ms.is_some() {
            self.first_position_at = Some(now);
            self.dirty = true;
        }

        // Skip intro / next episode prompt state machine.
        let pos = self.real_position(ctrl).unwrap_or(0);
        let prompt_open = self.mode != Mode::Hidden || self.picker.is_some() || self.paused;
        let prompt_busy = ctrl.loading || self.seek.is_some() || self.starting();
        let was_shown = self.prompts.shown();
        if self.prompts.tick(Now {
            at: now,
            pos_ms: pos,
            duration_ms: self.duration_now,
            open: prompt_open,
            busy: prompt_busy,
            lookup: self.lookup,
        }) {
            self.dirty = true;
        }
        if was_shown && !self.prompts.shown() && !prompt_open {
            self.closed_at = Some(now);
        }
        let controls_prompt = self.controls_prompt_visible();
        let prompt_visible = self.prompts.shown() || controls_prompt;
        if prompt_visible {
            self.prompt_offer = self.prompts.due();
        }
        let prompt_target = if prompt_visible { 1.0 } else { 0.0 };
        self.prompt_fade.ramp(
            prompt_target,
            Self::controls_fade_ms(if prompt_visible { 120 } else { 160 }),
            now,
        );
        if self.prompt_fade.step(now) {
            self.dirty = true;
        }
        if !self.prompt_fade.active() && self.prompt_fade.alpha <= 0.004 && !prompt_visible {
            self.prompt_offer = None;
        }
        let secs = if matches!(self.prompts.due(), Some(Offer::Next)) && self.prompts.advance {
            self.duration_now
                .map(|d| ((d - pos).max(0) + 999) / 1000)
                .filter(|s| (1..=10).contains(s))
        } else {
            None
        };
        if secs != self.prompt_secs {
            self.prompt_secs = secs;
            self.dirty = true;
        }
        if self.focus == FOCUS_PROMPT && (!controls_prompt || !self.prompt_ready()) {
            self.focus = FOCUS_LINE;
            self.dirty = true;
        }

        let dot_step = (now.duration_since(self.started).as_millis() / 300 % 3) as u8;
        if dot_step != self.dot_step {
            self.dot_step = dot_step;
            let waiting = self
                .seek
                .as_ref()
                .is_some_and(|seek| seek.sent.is_some() && seek.landed.is_none());
            if self.starting() || self.loading_visible || waiting {
                self.dirty = true;
            }
        }

        // Loading appears after 400 ms; never changes the mode by itself.
        if ctrl.loading {
            let since = *self.loading_since.get_or_insert(now);
            let visible = now.duration_since(since) >= Duration::from_millis(400);
            if visible != self.loading_visible {
                self.loading_visible = visible;
                self.dirty = true;
            }
        } else if self.loading_since.take().is_some() {
            self.loading_visible = false;
            self.dirty = true;
        }

        // Held direction repeat: taps grow into a scrub.
        if let Some(held) = self.held {
            if now >= held.next_repeat && self.picker.is_none() && !self.starting() {
                let sign = match held.key {
                    RemoteKey::Left | RemoteKey::Rewind => -1,
                    _ => 1,
                };
                let step = if matches!(held.key, RemoteKey::Rewind | RemoteKey::FastForward) {
                    30_000
                } else {
                    self.seek_repeat_step(now.duration_since(held.started))
                };
                self.seek_step(ctrl, sign * step, now, true);
                self.held = Some(Held {
                    next_repeat: now + Duration::from_millis(100),
                    ..held
                });
            }
        }

        // A settled gesture sends one seek; landing clears the chip 800 ms later.
        if let Some(seek) = self.seek.clone() {
            if let (Some(sent), None) = (seek.sent, seek.landed) {
                let landed = ctrl
                    .reported_position_ms
                    .is_some_and(|pos| (pos - seek.target).abs() <= 2000)
                    || now.duration_since(sent) >= SEEK_LAND_GRACE;
                if landed {
                    if let Some(current) = self.seek.as_mut() {
                        current.landed = Some(now);
                    }
                    self.dirty = true;
                }
            } else if let Some(landed_at) = seek.landed {
                if now.duration_since(landed_at) >= SEEK_CHIP_AFTER_LAND {
                    self.seek = None;
                    self.closed_at = Some(now);
                    self.dirty = true;
                }
            } else if self.last_key_down.is_none()
                && seek.sent.is_none()
                && now.duration_since(seek.last_step)
                    >= if seek.held {
                        SEEK_HOLD_WAIT
                    } else {
                        SEEK_TAP_WAIT
                    }
            {
                self.send_seek_now(session, now);
            }
        }

        // Expire a note and its stop arming together.
        if self
            .note
            .as_ref()
            .is_some_and(|(_, until, _)| now >= *until)
        {
            self.note = None;
            self.dirty = true;
        }
        if self
            .stop_armed
            .is_some_and(|at| now.duration_since(at) > STOP_ARM_TIME)
        {
            self.stop_armed = None;
            self.dirty = true;
        }

        // Auto-hide controls (only while no picker, key or skip is active).
        if self.mode == Mode::Controls
            && self.picker.is_none()
            && self.held.is_none()
            && self.seek.is_none()
        {
            let idle = now.duration_since(self.last_activity);
            if self.paused {
                if idle >= IDLE_PAUSED {
                    self.hide_controls(now, true);
                }
            } else if let Some(resumed) = self.resumed_at {
                if now.duration_since(resumed) >= RESUME_VISIBLE && idle >= RESUME_VISIBLE {
                    self.hide_controls(now, false);
                }
            } else {
                let limit = if self.focus == FOCUS_LINE {
                    IDLE_PLAYING_LINE
                } else {
                    IDLE_PLAYING_OPTION
                };
                if idle >= limit {
                    self.hide_controls(now, false);
                }
            }
        }

        let content = self.starting()
            || self.loading_visible
            || self.mode != Mode::Hidden
            || self.visual_mode != Mode::Hidden
            || self.fade.active()
            || self.stats != StatsMode::Off
            || self.picker.is_some()
            || self.seek.is_some()
            || self.note.is_some()
            || self.prompts.shown()
            || self.prompt_fade.active()
            || self.prompt_fade.alpha > 0.004;
        if !content {
            if self.drawn_any || self.dirty {
                self.dirty = false;
                return Frame::ClearOnce;
            }
            return Frame::Idle;
        }
        let display_sec = self.display_position(ctrl).map(|v| v / 1000);
        if self.dirty || display_sec != self.drawn_sec {
            self.dirty = false;
            Frame::Draw
        } else {
            Frame::Idle
        }
    }

    fn display_position(&self, ctrl: &ControlState) -> Option<i64> {
        self.real_position(ctrl)
    }

    /// True while the Starting splash phase is drawn (before playback begins).
    pub fn starting_phase(&self) -> bool {
        self.starting()
    }

    pub fn view<'a>(&'a self, ctrl: &'a ControlState) -> ControlsView<'a> {
        let seek = self.seek.as_ref().map(|seek| SeekView {
            delta_ms: seek.target - seek.origin,
            target_ms: seek.target,
            waiting: seek.sent.is_some() && seek.landed.is_none(),
            show_line: !seek.quiet
                && (seek.held
                    || (seek.target - seek.origin).abs() >= 60_000
                    || seek.sent.is_some()
                    || seek.landed.is_some()),
        });
        let prompt = self.prompt_offer.map(|offer| {
            let lit = if self.mode == Mode::Controls && self.picker.is_none() {
                self.focus == FOCUS_PROMPT && self.prompt_ready()
            } else {
                self.prompts.lit()
            };
            PromptView {
                offer,
                lit,
                lookup: self.lookup,
                seconds_left: if matches!(offer, Offer::Next) {
                    self.prompt_secs
                } else {
                    None
                },
                next: self.next.as_ref(),
                alpha: self.prompt_fade.alpha,
            }
        });
        ControlsView {
            mode: self.visual_mode,
            alpha: self.fade.alpha,
            stats: self.stats,
            paused: self.paused,
            focus: self.focus,
            title: &self.info.title,
            facts: &self.info.facts,
            starting: self.starting(),
            loading: self.loading_visible,
            hdr: ctrl
                .video
                .as_ref()
                .and_then(|v| v.hdr_type.as_deref())
                .map(|h| h != "SDR")
                .unwrap_or(self.info.hdr),
            notice: self.note.as_ref().map(|(text, _, _)| text.as_str()),
            notice_alert: self.note.as_ref().is_some_and(|(_, _, alert)| *alert),
            audio_tracks: &ctrl.audio_tracks,
            active_audio: ctrl.active_audio.as_ref(),
            subtitle_tracks: &ctrl.subtitle_tracks,
            selected_audio: ctrl.selected_audio,
            selected_subtitle: ctrl.selected_subtitle,
            subtitles_enabled: ctrl.subtitles_enabled,
            picker: self
                .picker
                .map(|picker| (picker.kind, picker.focus, picker.top)),
            elapsed_ms: self.display_position(ctrl),
            reported_ms: self.real_position(ctrl),
            duration_ms: ctrl.duration_ms.or(self.info.duration_ms),
            buffered_end_ms: ctrl.buffered_end_ms,
            buffer_percent: ctrl.buffer_percent,
            seek,
            anim_ms: u32::try_from(now_ms_since(self.started)).unwrap_or(u32::MAX),
            video: ctrl.video.as_ref(),
            instant_bitrate_bps: ctrl.instant_bitrate_bps,
            total_bitrate_bps: ctrl.total_bitrate_bps,
            buffering_count: ctrl.buffering_count,
            buffering_ms: ctrl.buffering_ms,
            session_elapsed_ms: ctrl.elapsed_ms,
            source: self.info.source.as_ref(),
            link_host: self.info.link_host.as_deref(),
            link_format: self.info.link_format.as_deref(),
            prompt,
        }
    }

    pub fn drawn(&mut self, ctrl: &ControlState) {
        self.drawn_any = self.starting()
            || self.loading_visible
            || self.mode != Mode::Hidden
            || self.visual_mode != Mode::Hidden
            || self.fade.active()
            || self.stats != StatsMode::Off
            || self.picker.is_some()
            || self.seek.is_some()
            || self.note.is_some()
            || self.prompts.shown()
            || self.prompt_fade.active()
            || self.prompt_fade.alpha > 0.004;
        self.drawn_sec = self.display_position(ctrl).map(|v| v / 1000);
        self.dirty = false;
    }

    /// Hide everything (playback stopping): the next tick commits one transparent frame.
    pub fn hide(&mut self) {
        if self.mode != Mode::Hidden
            || self.stats != StatsMode::Off
            || self.seek.is_some()
            || self.note.is_some()
        {
            self.closed_at = Some(Instant::now());
        }
        self.mode = Mode::Hidden;
        self.visual_mode = Mode::Hidden;
        self.fade.snap(0.0);
        self.stats = StatsMode::Off;
        self.picker = None;
        self.seek = None;
        self.note = None;
        self.stop_armed = None;
        self.prompt_offer = None;
        self.prompt_fade.snap(0.0);
        self.prompts.spend();
        self.drawn_any = false;
        self.dirty = true;
    }

    #[allow(dead_code)]
    pub fn note_text(&self) -> Option<&str> {
        self.note.as_ref().map(|(text, _, _)| text.as_str())
    }
}

fn now_ms_since(start: Instant) -> u64 {
    u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Frame {
    Draw,
    ClearOnce,
    Idle,
}

fn subtitle_language_label(name: &str) -> &str {
    name
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stats_cycle_off_short_full() {
        assert_eq!(StatsMode::Off.next(), StatsMode::Short);
        assert_eq!(StatsMode::Short.next(), StatsMode::Full);
        assert_eq!(StatsMode::Full.next(), StatsMode::Off);
    }

    #[test]
    fn focus_order_starts_on_the_line_and_has_three_options() {
        assert_eq!(FOCUS_LINE, 0);
        assert_eq!(FOCUS_AUDIO, 1);
        assert_eq!(FOCUS_SUBTITLES, 2);
        assert_eq!(FOCUS_STATS, 3);
        assert_eq!(FOCUS_PROMPT, 4);
    }

    #[test]
    fn fade_reverses_midway_and_snaps_to_target() {
        let start = Instant::now();
        let mut fade = Fade::new();
        fade.ramp(1.0, 120, start);
        fade.step(start + Duration::from_millis(60));
        let mid = fade.alpha;
        assert!(mid > 0.0 && mid < 1.0);
        fade.ramp(0.0, 160, start + Duration::from_millis(60));
        fade.step(start + Duration::from_millis(60));
        assert!((fade.alpha - mid).abs() < 0.001);
        fade.step(start + Duration::from_millis(400));
        assert_eq!(fade.alpha, 0.0);
        assert!(!fade.active());
    }
}
