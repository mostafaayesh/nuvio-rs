//! Playback controls overlay v3 ("the player is the Detail sheet, lowered") and the stats-for-nerds
//! state machine, drawn on the app surface above the Starfish hardware video plane.
//! Design: docs/PLAYBACK-CONTROLS-V3.md.

use std::time::{Duration, Instant};

use nuvio_play_uri::uriprobe_drive::{
    AudioTrack, ControlState, SubtitleTrack, UriSession, VideoStats,
};
use webos_wayland::{KeyState, RemoteKey};

use crate::torbox_ui::{NowPlaying, StreamFacts};

const IDLE_PLAYING: Duration = Duration::from_secs(4);
const IDLE_PAUSED: Duration = Duration::from_secs(6);
const NOTE_TIME: Duration = Duration::from_secs(4);
const PEEK_SEND: Duration = Duration::from_millis(500);
const PEEK_HIDE: Duration = Duration::from_millis(1200);
const SCRUB_IDLE: Duration = Duration::from_secs(8);
/// Back does nothing for this long after any picker, scrub, skip, stats or sheet closes.
pub const BACK_GUARD: Duration = Duration::from_millis(600);

/// Row order, left to right, with the line as its own focus above the keys.
pub const FOCUS_PLAY: usize = 0;
pub const FOCUS_BACK10: usize = 1;
pub const FOCUS_FORWARD30: usize = 2;
pub const FOCUS_AUDIO: usize = 3;
pub const FOCUS_SUBTITLES: usize = 4;
pub const FOCUS_STATS: usize = 5;
pub const FOCUS_LINE: usize = 6;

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
    Full,
    Scrub,
    Peek,
    Settled,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatsMode {
    Off,
    Bar,
    Full,
}

impl StatsMode {
    fn next(self) -> Self {
        match self {
            Self::Off => Self::Bar,
            Self::Bar => Self::Full,
            Self::Full => Self::Off,
        }
    }
}

/// Everything the overlay painter reads for one frame.
pub struct ControlsView<'a> {
    pub mode: Mode,
    pub stats: StatsMode,
    pub paused: bool,
    pub focus: usize,
    pub title: &'a str,
    pub facts: &'a str,
    pub elapsed_ms: Option<i64>,
    pub reported_ms: Option<i64>,
    pub duration_ms: Option<i64>,
    pub starting: bool,
    pub hdr: bool,
    pub notice: Option<&'a str>,
    pub jumping: bool,
    pub tint: [f32; 4],
    pub audio_tracks: &'a [AudioTrack],
    pub subtitle_tracks: &'a [SubtitleTrack],
    pub selected_audio: Option<usize>,
    pub selected_subtitle: Option<usize>,
    pub subtitles_enabled: bool,
    /// `(kind, focused row, first visible row)` of the open track picker.
    pub picker: Option<(TrackKind, usize, usize)>,
    pub buffered_end_ms: Option<i64>,
    pub buffer_percent: Option<i64>,
    pub loading: bool,
    pub anim_ms: u32,
    pub video: Option<&'a VideoStats>,
    pub instant_bitrate_bps: Option<u64>,
    pub total_bitrate_bps: Option<u64>,
    pub buffering_count: u32,
    pub buffering_ms: u64,
    pub session_elapsed_ms: u64,
    pub buffer_graph: [u8; 40],
    pub start_latency_ms: Option<i64>,
    pub last_jump_ms: Option<i64>,
    pub source: Option<&'a StreamFacts>,
    pub link_host: Option<&'a str>,
    pub link_format: Option<&'a str>,
    pub tv_release: &'a str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Held {
    key: RemoteKey,
    started: Instant,
    next_repeat: Instant,
}

pub struct Overlay {
    pub info: NowPlaying,
    mode: Mode,
    pub focus: usize,
    last_key_focus: usize,
    pub paused: bool,
    stats: StatsMode,
    last_activity: Instant,
    last_key_down: Option<(RemoteKey, Instant)>,
    back_held: bool,
    held: Option<Held>,
    scrub_target: Option<i64>,
    peek_target: Option<i64>,
    peek_sent_at: Option<Instant>,
    override_target: Option<(i64, Instant)>,
    anim_until: Instant,
    note: Option<(String, Instant)>,
    drawn_any: bool,
    drawn_sec: Option<i64>,
    dirty: bool,
    picker: Option<PickerState>,
    started: Instant,
    loading_since: Option<Instant>,
    loading_shown: bool,
    loading_visible: bool,
    closed_at: Option<Instant>,
    duration_now: Option<i64>,
    first_position_at: Option<Instant>,
    start_latency_ms: Option<i64>,
    last_jump_ms: Option<i64>,
    buffer_graph: [u8; 40],
    graph_sec: Option<i64>,
}

impl Overlay {
    pub fn new(info: NowPlaying) -> Self {
        let now = Instant::now();
        Self {
            info,
            mode: Mode::Full,
            focus: FOCUS_PLAY,
            last_key_focus: FOCUS_PLAY,
            paused: false,
            stats: StatsMode::Off,
            last_activity: now,
            last_key_down: None,
            back_held: false,
            held: None,
            scrub_target: None,
            peek_target: None,
            peek_sent_at: None,
            override_target: None,
            anim_until: now + Duration::from_millis(200),
            note: None,
            drawn_any: false,
            drawn_sec: None,
            dirty: true,
            picker: None,
            started: now,
            loading_since: None,
            loading_shown: false,
            loading_visible: false,
            closed_at: None,
            duration_now: None,
            first_position_at: None,
            start_latency_ms: None,
            last_jump_ms: None,
            buffer_graph: [0; 40],
            graph_sec: None,
        }
    }

    #[allow(dead_code)]
    pub fn is_hidden(&self) -> bool {
        self.mode == Mode::Hidden
    }

    fn show(&mut self, now: Instant, mode: Mode) {
        if mode != Mode::Full && self.mode == Mode::Full {
            self.closed_at = Some(now);
        }
        self.mode = mode;
        self.last_activity = now;
        self.anim_until = now + Duration::from_millis(200);
        self.dirty = true;
    }

    fn close_to(&mut self, now: Instant, mode: Mode) {
        if self.mode != mode {
            self.closed_at = Some(now);
        }
        self.mode = mode;
        self.dirty = true;
    }

    fn set_note(&mut self, text: impl Into<String>, now: Instant) {
        self.note = Some((text.into(), now + NOTE_TIME));
        self.dirty = true;
    }

    fn real_position(&self, ctrl: &ControlState) -> Option<i64> {
        ctrl.reported_position_ms
            .or(ctrl.position_ms)
            .filter(|v| *v > 0)
    }

    fn limit_ms(&self) -> Option<i64> {
        self.duration_now
            .or(self.info.duration_ms)
            .filter(|d| *d > 0)
            .map(|d| (d - 1000).max(0))
    }

    fn clamp_target(&self, value: i64) -> i64 {
        value.max(0).min(self.limit_ms().unwrap_or(i64::MAX / 4))
    }

    fn seek_step(&self, held_for: Duration) -> i64 {
        if held_for >= Duration::from_secs(3) {
            60_000
        } else if held_for >= Duration::from_millis(1500) {
            30_000
        } else {
            10_000
        }
    }

    /// Base for a jump: an in-flight target when present, so quick skip presses add up.
    fn seek_base(&self, ctrl: &ControlState) -> i64 {
        self.override_target
            .map(|(target, _)| target)
            .or_else(|| self.real_position(ctrl))
            .unwrap_or(0)
    }

    fn begin_scrub(&mut self, ctrl: &ControlState, now: Instant) {
        self.scrub_target = Some(self.seek_base(ctrl));
        self.override_target = None;
        self.show(now, Mode::Scrub);
    }

    fn peek_step(&mut self, ctrl: &ControlState, delta_ms: i64, now: Instant) {
        self.duration_now = ctrl.duration_ms.or(self.info.duration_ms);
        let base = self
            .peek_target
            .or_else(|| self.override_target.map(|(t, _)| t))
            .or_else(|| self.real_position(ctrl))
            .unwrap_or(0);
        self.peek_target = Some(self.clamp_target(base + delta_ms));
        self.peek_sent_at = None;
        if self.mode != Mode::Peek {
            self.mode = Mode::Peek;
        }
        self.last_activity = now;
        self.dirty = true;
    }

    fn send_seek(&mut self, target: i64, session: &mut UriSession<()>, now: Instant) {
        match session.request_seek(target) {
            Ok(()) => {
                self.override_target = Some((target, now));
                self.dirty = true;
            }
            Err(_) => {
                self.set_note("Couldn't jump", now);
            }
        }
    }

    fn jump_by(
        &mut self,
        ctrl: &ControlState,
        delta_ms: i64,
        session: &mut UriSession<()>,
        now: Instant,
    ) {
        let base = self.seek_base(ctrl);
        self.send_seek(self.clamp_target(base + delta_ms), session, now);
        self.last_activity = now;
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
                self.last_activity = now;
            }
            Err(_) => {
                self.set_note(
                    if want_pause {
                        "Couldn't pause"
                    } else {
                        "Couldn't play"
                    },
                    now,
                );
            }
        }
        self.anim_until = now + Duration::from_millis(160);
        self.dirty = true;
    }

    fn explicit_pause(&mut self, paused: bool, session: &mut UriSession<()>, now: Instant) {
        if self.paused == paused {
            self.show(now, Mode::Full);
            return;
        }
        let result = if paused {
            session.request_pause()
        } else {
            session.request_play()
        };
        if result.is_ok() {
            self.paused = paused;
        } else {
            self.set_note(
                if paused {
                    "Couldn't pause"
                } else {
                    "Couldn't play"
                },
                now,
            );
        }
        self.show(now, Mode::Full);
    }

    fn cycle_stats(&mut self, now: Instant) {
        self.stats = self.stats.next();
        self.last_activity = now;
        self.dirty = true;
    }

    fn open_picker(&mut self, kind: TrackKind, ctrl: &ControlState, now: Instant) {
        let focus = match kind {
            TrackKind::Audio => {
                if ctrl.audio_tracks.is_empty() {
                    self.set_note("No audio tracks listed for this stream", now);
                    return;
                }
                ctrl.selected_audio
                    .unwrap_or(0)
                    .min(ctrl.audio_tracks.len().saturating_sub(1))
            }
            TrackKind::Subtitles => {
                if ctrl.subtitle_tracks.is_empty() {
                    self.set_note("No subtitle tracks in this stream", now);
                    return;
                }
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
        if self.mode != Mode::Full {
            self.mode = Mode::Full;
        }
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
                    self.set_note("Couldn't change audio", now);
                }
            }
            TrackKind::Subtitles => {
                let choice = if picker.focus == 0 {
                    None
                } else {
                    Some(picker.focus - 1)
                };
                if session.request_select_subtitle(choice).is_err() {
                    self.set_note("Couldn't change subtitles", now);
                }
            }
        }
        let _ = ctrl;
        self.picker = None;
        self.closed_at = Some(now);
        self.last_activity = now;
        self.dirty = true;
    }

    fn flush_peek(&mut self, session: &mut UriSession<()>, now: Instant) {
        if let Some(target) = self.peek_target.take() {
            self.send_seek(target, session, now);
            self.peek_sent_at = Some(now);
            self.last_activity = now;
        }
    }

    /// Hide stats first (when any is open), then the sheet/strip, guarding Back afterwards.
    fn back_step(
        &mut self,
        ctrl: &ControlState,
        session: &mut UriSession<()>,
        now: Instant,
    ) -> bool {
        if self
            .closed_at
            .is_some_and(|at| now.duration_since(at) < BACK_GUARD)
        {
            return false;
        }
        // 1. Picker, scrub or skip.
        if self.picker.is_some() {
            self.close_picker(now);
            return false;
        }
        if self.mode == Mode::Scrub {
            self.scrub_target = None;
            self.mode = Mode::Full;
            self.focus = FOCUS_LINE;
            self.last_key_focus = FOCUS_LINE;
            self.closed_at = Some(now);
            self.dirty = true;
            return false;
        }
        if self.mode == Mode::Peek {
            self.peek_target = None;
            self.peek_sent_at = None;
            self.held = None;
            self.override_target = None;
            self.close_to(now, Mode::Full);
            return false;
        }
        // 2. Stats.
        if self.stats != StatsMode::Off {
            self.stats = StatsMode::Off;
            self.closed_at = Some(now);
            self.dirty = true;
            return false;
        }
        // Opening: Back stops playback rather than hiding the starting sheet.
        if !ctrl.ready {
            return true;
        }
        // 3. Controls.
        if matches!(self.mode, Mode::Full | Mode::Settled) {
            self.close_to(now, Mode::Hidden);
            return false;
        }
        // 4. Stop playback (via Stop/Back when nothing is open).
        let _ = (ctrl, session);
        true
    }

    /// Handle one remote key. Returns true when playback should stop.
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
            if self.mode == Mode::Peek {
                self.flush_peek(session, now);
            }
            return false;
        }
        self.last_key_down = Some((key, now));
        self.dirty = true;
        self.anim_until = now + Duration::from_millis(140);

        let ctrl = session.control_state();
        self.duration_now = ctrl.duration_ms.or(self.info.duration_ms);
        if ctrl.paused != self.paused {
            self.paused = ctrl.paused;
        }

        // Back closes one thing at a time and obeys the 600 ms guard. Stop always stops.
        if key == RemoteKey::Back {
            return self.back_step(&ctrl, session, now);
        }
        if key == RemoteKey::Stop {
            return true;
        }
        if key == RemoteKey::Info {
            self.cycle_stats(now);
            return false;
        }

        // Picker owns the arrows / OK / Audio / Subtitles.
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
            const VISIBLE: usize = 6;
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

        // Starting: skip/line/track keys unavailable until the media reports ready.
        if !ctrl.ready {
            if key == RemoteKey::Audio {
                // unavailable up front
                return false;
            }
            if key == RemoteKey::Subtitles {
                return false;
            }
            if matches!(
                key,
                RemoteKey::Ok
                    | RemoteKey::Up
                    | RemoteKey::Down
                    | RemoteKey::Left
                    | RemoteKey::Right
                    | RemoteKey::Play
                    | RemoteKey::Pause
                    | RemoteKey::PlayPause
                    | RemoteKey::Rewind
                    | RemoteKey::FastForward
            ) {
                return false;
            }
            return false;
        }

        if key == RemoteKey::Audio {
            self.open_picker(TrackKind::Audio, &ctrl, now);
            return false;
        }
        if key == RemoteKey::Subtitles {
            self.open_picker(TrackKind::Subtitles, &ctrl, now);
            return false;
        }

        // Settled: OK plays at once; every other key behaves as in Hidden.
        if self.mode == Mode::Settled && key == RemoteKey::Ok {
            self.note = None;
            self.explicit_pause(false, session, now);
            return false;
        }

        if matches!(self.mode, Mode::Hidden | Mode::Settled) {
            if self.mode == Mode::Settled {
                self.mode = Mode::Hidden;
            }
            match key {
                RemoteKey::Left => {
                    self.peek_step(&ctrl, -10_000, now);
                    self.held = Some(Held {
                        key,
                        started: now,
                        next_repeat: now + Duration::from_millis(420),
                    });
                }
                RemoteKey::Right => {
                    self.peek_step(&ctrl, 30_000, now);
                    self.held = Some(Held {
                        key,
                        started: now,
                        next_repeat: now + Duration::from_millis(420),
                    });
                }
                RemoteKey::Rewind => {
                    self.peek_step(&ctrl, -10_000, now);
                    self.held = Some(Held {
                        key,
                        started: now,
                        next_repeat: now + Duration::from_millis(420),
                    });
                }
                RemoteKey::FastForward => {
                    self.peek_step(&ctrl, 30_000, now);
                    self.held = Some(Held {
                        key,
                        started: now,
                        next_repeat: now + Duration::from_millis(420),
                    });
                }
                RemoteKey::PlayPause => {
                    self.note = None;
                    self.toggle_pause(session, now);
                    self.show(now, Mode::Full);
                }
                RemoteKey::Play => self.explicit_pause(false, session, now),
                RemoteKey::Pause => self.explicit_pause(true, session, now),
                RemoteKey::Info => self.cycle_stats(now),
                _ => self.show(now, Mode::Full),
            }
            return false;
        }

        if self.mode == Mode::Peek {
            match key {
                RemoteKey::Left => {
                    self.peek_step(&ctrl, -10_000, now);
                    self.held = Some(Held {
                        key,
                        started: now,
                        next_repeat: now + Duration::from_millis(420),
                    });
                }
                RemoteKey::Right => {
                    self.peek_step(&ctrl, 30_000, now);
                    self.held = Some(Held {
                        key,
                        started: now,
                        next_repeat: now + Duration::from_millis(420),
                    });
                }
                RemoteKey::Rewind => {
                    self.peek_step(&ctrl, -10_000, now);
                    self.held = Some(Held {
                        key,
                        started: now,
                        next_repeat: now + Duration::from_millis(420),
                    });
                }
                RemoteKey::FastForward => {
                    self.peek_step(&ctrl, 30_000, now);
                    self.held = Some(Held {
                        key,
                        started: now,
                        next_repeat: now + Duration::from_millis(420),
                    });
                }
                RemoteKey::Ok => {
                    self.flush_peek(session, now);
                    self.show(now, Mode::Full);
                }
                RemoteKey::PlayPause => {
                    self.flush_peek(session, now);
                    self.toggle_pause(session, now);
                    self.show(now, Mode::Full);
                }
                RemoteKey::Play => self.explicit_pause(false, session, now),
                RemoteKey::Pause => self.explicit_pause(true, session, now),
                _ => {
                    self.flush_peek(session, now);
                    self.show(now, Mode::Full);
                }
            }
            return false;
        }

        if self.mode == Mode::Scrub {
            match key {
                RemoteKey::Left => self.scrub_by(-10_000, now),
                RemoteKey::Right => self.scrub_by(10_000, now),
                RemoteKey::Rewind => self.scrub_by(-30_000, now),
                RemoteKey::FastForward => self.scrub_by(30_000, now),
                RemoteKey::Ok => {
                    if let Some(target) = self.scrub_target.take() {
                        self.send_seek(target, session, now);
                    }
                    self.mode = Mode::Full;
                    self.focus = FOCUS_LINE;
                    self.last_key_focus = FOCUS_LINE;
                    self.last_activity = now;
                    self.dirty = true;
                }
                RemoteKey::PlayPause => {
                    if let Some(target) = self.scrub_target.take() {
                        self.send_seek(target, session, now);
                    }
                    self.mode = Mode::Full;
                    self.focus = FOCUS_LINE;
                    self.last_key_focus = FOCUS_LINE;
                    self.last_activity = now;
                    self.dirty = true;
                }
                RemoteKey::Play => {
                    if let Some(target) = self.scrub_target.take() {
                        self.send_seek(target, session, now);
                    }
                    self.explicit_pause(false, session, now);
                }
                RemoteKey::Pause => {
                    self.scrub_target = None;
                    self.explicit_pause(true, session, now);
                }
                _ => {}
            }
            if matches!(key, RemoteKey::Left | RemoteKey::Right) {
                self.held = Some(Held {
                    key,
                    started: now,
                    next_repeat: now + Duration::from_millis(420),
                });
            }
            return false;
        }

        // Full sheet.
        match key {
            RemoteKey::Ok => match self.focus {
                FOCUS_PLAY => self.toggle_pause(session, now),
                FOCUS_BACK10 => self.jump_by(&ctrl, -10_000, session, now),
                FOCUS_FORWARD30 => self.jump_by(&ctrl, 30_000, session, now),
                FOCUS_AUDIO => self.open_picker(TrackKind::Audio, &ctrl, now),
                FOCUS_SUBTITLES => self.open_picker(TrackKind::Subtitles, &ctrl, now),
                FOCUS_STATS => self.cycle_stats(now),
                FOCUS_LINE => self.toggle_pause(session, now),
                _ => {}
            },
            RemoteKey::Left | RemoteKey::Right => {
                if self.focus == FOCUS_LINE {
                    self.begin_scrub(&ctrl, now);
                    let delta = if key == RemoteKey::Left {
                        -10_000
                    } else {
                        10_000
                    };
                    self.scrub_by(delta, now);
                    self.held = Some(Held {
                        key,
                        started: now,
                        next_repeat: now + Duration::from_millis(420),
                    });
                } else {
                    let next = if key == RemoteKey::Left {
                        self.focus.saturating_sub(1)
                    } else {
                        (self.focus + 1).min(FOCUS_STATS)
                    };
                    if next != self.focus {
                        self.focus = next;
                        self.last_key_focus = next;
                        self.last_activity = now;
                        self.dirty = true;
                    }
                }
            }
            RemoteKey::Up => {
                if !self.starting(&ctrl) {
                    self.focus = FOCUS_LINE;
                    self.last_activity = now;
                    self.dirty = true;
                }
            }
            RemoteKey::Down => {
                if self.focus == FOCUS_LINE {
                    self.focus = self.last_key_focus.min(FOCUS_STATS);
                } else {
                    self.close_to(now, Mode::Hidden);
                    return false;
                }
                self.last_activity = now;
                self.dirty = true;
            }
            RemoteKey::PlayPause => {
                self.toggle_pause(session, now);
                self.last_activity = now;
            }
            RemoteKey::Play => self.explicit_pause(false, session, now),
            RemoteKey::Pause => self.explicit_pause(true, session, now),
            RemoteKey::Rewind => self.jump_by(&ctrl, -10_000, session, now),
            RemoteKey::FastForward => self.jump_by(&ctrl, 30_000, session, now),
            _ => {
                self.last_activity = now;
                self.dirty = true;
            }
        }
        if self.mode == Mode::Full {
            self.last_activity = now;
        }
        false
    }

    fn starting(&self, ctrl: &ControlState) -> bool {
        !ctrl.ready
    }

    fn scrub_by(&mut self, delta_ms: i64, now: Instant) {
        let base = self
            .scrub_target
            .or_else(|| self.override_target.map(|(t, _)| t))
            .unwrap_or(0);
        self.scrub_target = Some(self.clamp_target(base + delta_ms));
        self.last_activity = now;
        self.dirty = true;
    }

    /// Advance timers, capture stats, and decide what this tick commits.
    pub fn tick(
        &mut self,
        now: Instant,
        ctrl: &ControlState,
        session: &mut UriSession<()>,
    ) -> Frame {
        self.duration_now = ctrl.duration_ms.or(self.info.duration_ms);
        if ctrl.paused != self.paused {
            self.paused = ctrl.paused;
            self.dirty = true;
        }
        if self.first_position_at.is_none() && ctrl.reported_position_ms.is_some() {
            self.first_position_at = Some(now);
            self.start_latency_ms = Some(
                i64::try_from(now.duration_since(self.started).as_micros()).unwrap_or(i64::MAX)
                    / 1000,
            );
            self.dirty = true;
        }
        // Buffer graph and stats clock: sample once per displayed second.
        let sec = self.display_position(ctrl).map(|v| v / 1000);
        if sec != self.graph_sec && sec.is_some() {
            self.graph_sec = sec;
            let ahead_secs = match (ctrl.buffered_end_ms, ctrl.reported_position_ms) {
                (Some(end), Some(pos)) => ((end - pos).max(0) as f64 / 1000.0).clamp(0.0, 60.0),
                _ => 0.0,
            };
            let value = ahead_secs.round().clamp(0.0, 60.0) as u8;
            self.buffer_graph.rotate_left(1);
            self.buffer_graph[39] = value;
            if self.stats != StatsMode::Off && self.mode == Mode::Hidden {
                self.dirty = true;
            }
        }

        // Buffering: after 400 ms show the loading line (even from Hidden); clear when it ends.
        if ctrl.loading {
            let since = *self.loading_since.get_or_insert(now);
            let waiting = now.duration_since(since) >= Duration::from_millis(400);
            if waiting != self.loading_visible {
                self.loading_visible = waiting;
                self.dirty = true;
            }
            if waiting && !self.loading_shown && self.mode == Mode::Hidden && self.picker.is_none()
            {
                self.loading_shown = true;
                self.mode = Mode::Peek;
                self.dirty = true;
            }
        } else if self.loading_since.take().is_some() {
            self.loading_shown = false;
            self.loading_visible = false;
            self.dirty = true;
            if self.mode == Mode::Peek && self.peek_target.is_none() {
                self.close_to(now, Mode::Hidden);
            }
        }

        // Settle a finished seek override.
        if let Some((target, at)) = self.override_target {
            let landed = ctrl
                .reported_position_ms
                .is_some_and(|pos| (pos - target).abs() <= 2000);
            if landed {
                self.last_jump_ms = Some(
                    i64::try_from(now.duration_since(at).as_micros()).unwrap_or(i64::MAX) / 1000,
                );
                self.override_target = None;
                self.dirty = true;
            } else if now.duration_since(at) >= Duration::from_secs(3) {
                self.override_target = None;
                self.dirty = true;
            }
        }
        // Expire a note.
        if let Some((_, until)) = &self.note {
            if now >= *until {
                self.note = None;
                self.dirty = true;
            }
        }
        // Held direction repeat (Scrub and Peek).
        if let Some(held) = self.held {
            if now >= held.next_repeat && matches!(self.mode, Mode::Scrub | Mode::Peek) {
                let sign = match held.key {
                    RemoteKey::Left | RemoteKey::Rewind => -1,
                    _ => 1,
                };
                let step = self.seek_step(now.duration_since(held.started));
                match self.mode {
                    Mode::Scrub => {
                        let base = self.scrub_target.unwrap_or(0) + sign * step;
                        self.scrub_target = Some(self.clamp_target(base));
                        self.last_activity = now;
                        self.dirty = true;
                    }
                    Mode::Peek => {
                        let base = self
                            .peek_target
                            .or_else(|| self.override_target.map(|(t, _)| t))
                            .or_else(|| self.real_position(ctrl))
                            .unwrap_or(0)
                            + sign * step;
                        self.peek_target = Some(self.clamp_target(base));
                        self.peek_sent_at = None;
                        self.last_activity = now;
                        self.dirty = true;
                    }
                    _ => {}
                }
                self.held = Some(Held {
                    next_repeat: now + Duration::from_millis(100),
                    ..held
                });
            }
        }
        // Peek: send 500 ms after the last step, hide 1.2 s after the send.
        if self.mode == Mode::Peek
            && self.peek_target.is_some()
            && self.peek_sent_at.is_none()
            && now.duration_since(self.last_activity) >= PEEK_SEND
            && self.last_key_down.is_none()
        {
            self.flush_peek(session, now);
        }
        if self.mode == Mode::Peek
            && self.peek_target.is_none()
            && self
                .peek_sent_at
                .is_some_and(|sent| now.duration_since(sent) >= PEEK_HIDE)
            && self.held.is_none()
            && !self.loading_visible
        {
            self.close_to(now, Mode::Hidden);
        }
        // Auto-hide / auto-settle while nothing is being chosen.
        let idle = now.duration_since(self.last_activity);
        if self.mode == Mode::Full
            && self.held.is_none()
            && self.last_key_down.is_none()
            && self.picker.is_none()
        {
            if self.paused && idle >= IDLE_PAUSED {
                self.close_to(now, Mode::Settled);
            } else if !self.paused && idle >= IDLE_PLAYING {
                self.close_to(now, Mode::Hidden);
            }
        }
        if self.mode == Mode::Scrub && idle >= SCRUB_IDLE && self.held.is_none() {
            self.scrub_target = None;
            self.mode = Mode::Full;
            self.focus = FOCUS_LINE;
            self.last_key_focus = FOCUS_LINE;
            self.closed_at = Some(now);
            self.dirty = true;
        }

        if self.mode == Mode::Hidden && self.stats == StatsMode::Off {
            if self.drawn_any || self.dirty {
                self.dirty = false;
                return Frame::ClearOnce;
            }
            return Frame::Idle;
        }
        if self.loading_visible {
            self.dirty = true;
        }
        let animating = now < self.anim_until;
        let display_sec = self.display_position(ctrl).map(|v| v / 1000);
        if self.dirty || animating || display_sec != self.drawn_sec {
            self.dirty = false;
            Frame::Draw
        } else {
            Frame::Idle
        }
    }

    fn display_position(&self, ctrl: &ControlState) -> Option<i64> {
        match self.mode {
            Mode::Scrub => self.scrub_target.or_else(|| self.real_position(ctrl)),
            Mode::Peek => self
                .peek_target
                .or_else(|| self.override_target.map(|(t, _)| t))
                .or_else(|| self.real_position(ctrl)),
            _ => self
                .override_target
                .map(|(t, _)| t)
                .or_else(|| self.real_position(ctrl))
                .or(ctrl.position_ms),
        }
    }

    pub fn view<'a>(&'a self, ctrl: &'a ControlState) -> ControlsView<'a> {
        ControlsView {
            mode: self.mode,
            stats: self.stats,
            paused: self.paused,
            focus: self.focus,
            title: &self.info.title,
            facts: &self.info.facts,
            elapsed_ms: self.display_position(ctrl),
            reported_ms: self.real_position(ctrl),
            duration_ms: ctrl.duration_ms.or(self.info.duration_ms),
            starting: !ctrl.ready,
            hdr: ctrl
                .video
                .as_ref()
                .and_then(|v| v.hdr_type.as_deref())
                .map(|h| h != "SDR")
                .unwrap_or(self.info.hdr),
            notice: self.note.as_ref().map(|(text, _)| text.as_str()),
            jumping: self.override_target.is_some() || ctrl.seek_target_ms.is_some(),
            tint: self.info.tint,
            audio_tracks: &ctrl.audio_tracks,
            subtitle_tracks: &ctrl.subtitle_tracks,
            selected_audio: ctrl.selected_audio,
            selected_subtitle: ctrl.selected_subtitle,
            subtitles_enabled: ctrl.subtitles_enabled,
            picker: self.picker.map(|p| (p.kind, p.focus, p.top)),
            buffered_end_ms: ctrl.buffered_end_ms,
            buffer_percent: ctrl.buffer_percent,
            loading: self.loading_visible,
            anim_ms: u32::try_from(self.started.elapsed().as_millis()).unwrap_or(u32::MAX),
            video: ctrl.video.as_ref(),
            instant_bitrate_bps: ctrl.instant_bitrate_bps,
            total_bitrate_bps: ctrl.total_bitrate_bps,
            buffering_count: ctrl.buffering_count,
            buffering_ms: ctrl.buffering_ms,
            session_elapsed_ms: ctrl.elapsed_ms,
            buffer_graph: self.buffer_graph,
            start_latency_ms: self.start_latency_ms,
            last_jump_ms: self.last_jump_ms,
            source: self.info.source.as_ref(),
            link_host: self.info.link_host.as_deref(),
            link_format: self.info.link_format.as_deref(),
            tv_release: &self.info.tv_release,
        }
    }

    pub fn drawn(&mut self, ctrl: &ControlState) {
        self.drawn_any = self.mode != Mode::Hidden || self.stats != StatsMode::Off;
        self.drawn_sec = self.display_position(ctrl).map(|v| v / 1000);
        self.dirty = false;
    }

    /// Hide everything (playback stopping): the next tick commits one transparent frame.
    pub fn hide(&mut self) {
        if self.mode != Mode::Hidden || self.stats != StatsMode::Off {
            self.closed_at = Some(Instant::now());
        }
        self.mode = Mode::Hidden;
        self.stats = StatsMode::Off;
        self.picker = None;
        self.note = None;
        self.drawn_any = false;
        self.dirty = true;
    }

    #[allow(dead_code)]
    pub fn note_text(&self) -> Option<&str> {
        self.note.as_ref().map(|(text, _)| text.as_str())
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Frame {
    Draw,
    ClearOnce,
    Idle,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stats_cycle_off_bar_full() {
        assert_eq!(StatsMode::Off.next(), StatsMode::Bar);
        assert_eq!(StatsMode::Bar.next(), StatsMode::Full);
        assert_eq!(StatsMode::Full.next(), StatsMode::Off);
    }

    #[test]
    fn focus_order_is_play_through_stats_with_line_separate() {
        assert_eq!(FOCUS_PLAY, 0);
        assert_eq!(FOCUS_BACK10, 1);
        assert_eq!(FOCUS_FORWARD30, 2);
        assert_eq!(FOCUS_AUDIO, 3);
        assert_eq!(FOCUS_SUBTITLES, 4);
        assert_eq!(FOCUS_STATS, 5);
        assert_eq!(FOCUS_LINE, 6);
    }
}
