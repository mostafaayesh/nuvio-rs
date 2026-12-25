//! Playback controls overlay: "one line, one lamp, three keys" (docs/PLAYBACK-CONTROLS-DESIGN.md),
//! drawn on the app surface above the Starfish hardware video plane.

use std::time::{Duration, Instant};

use nuvio_play_uri::uriprobe_drive::{AudioTrack, ControlState, SubtitleTrack, UriSession};
use webos_wayland::{KeyState, RemoteKey};

use crate::torbox_ui::NowPlaying;

const IDLE_PLAYING: Duration = Duration::from_secs(4);
const IDLE_PAUSED: Duration = Duration::from_secs(6);
const NOTE_TIME: Duration = Duration::from_secs(4);
const PEEK_SEND: Duration = Duration::from_millis(500);
const PEEK_HIDE: Duration = Duration::from_millis(1200);
const SCRUB_IDLE: Duration = Duration::from_secs(8);

pub const FOCUS_BACK10: usize = 0;
pub const FOCUS_PLAY_PAUSE: usize = 1;
pub const FOCUS_FORWARD30: usize = 2;
pub const FOCUS_LINE: usize = 3;
pub const FOCUS_AUDIO: usize = 4;
pub const FOCUS_SUBTITLES: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrackKind {
    Audio,
    Subtitles,
}

#[derive(Clone, Copy, Debug)]
struct PickerState {
    kind: TrackKind,
    focus: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Hidden,
    Full,
    Scrub,
    Peek,
    Settled,
}

/// Everything the overlay painter reads for one frame.
pub struct ControlsView<'a> {
    pub mode: Mode,
    pub paused: bool,
    pub focus: usize,
    pub title: &'a str,
    pub facts: &'a str,
    pub elapsed_ms: Option<i64>,
    pub reported_ms: Option<i64>,
    pub duration_ms: Option<i64>,
    pub target_ms: Option<i64>,
    pub starting: bool,
    pub hdr: bool,
    pub note: Option<&'a str>,
    pub tint: [f32; 4],
    pub audio_tracks: &'a [AudioTrack],
    pub subtitle_tracks: &'a [SubtitleTrack],
    pub selected_audio: Option<usize>,
    pub selected_subtitle: Option<usize>,
    pub subtitles_enabled: bool,
    pub picker: Option<(TrackKind, usize)>,
    pub buffered_end_ms: Option<i64>,
    pub buffer_percent: Option<i64>,
    pub loading: bool,
    pub anim_ms: u32,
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
    last_activity: Instant,
    last_key_down: Option<(RemoteKey, Instant)>,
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
}

impl Overlay {
    pub fn new(info: NowPlaying) -> Self {
        let now = Instant::now();
        Self {
            info,
            mode: Mode::Full,
            focus: FOCUS_PLAY_PAUSE,
            last_key_focus: FOCUS_PLAY_PAUSE,
            paused: false,
            last_activity: now,
            last_key_down: None,
            held: None,
            scrub_target: None,
            peek_target: None,
            peek_sent_at: None,
            override_target: None,
            anim_until: now + Duration::from_millis(220),
            note: None,
            drawn_any: false,
            drawn_sec: None,
            dirty: true,
            picker: None,
            started: now,
            loading_since: None,
            loading_shown: false,
            loading_visible: false,
        }
    }

    #[allow(dead_code)]
    pub fn is_hidden(&self) -> bool {
        self.mode == Mode::Hidden
    }

    fn show(&mut self, now: Instant, mode: Mode) {
        self.mode = mode;
        self.last_activity = now;
        self.anim_until = now + Duration::from_millis(220);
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
        self.info.duration_ms.map(|d| (d - 1000).max(0))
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

    fn begin_scrub(&mut self, ctrl: &ControlState, now: Instant) {
        self.scrub_target = Some(self.real_position(ctrl).unwrap_or(0));
        self.override_target = None;
        self.show(now, Mode::Scrub);
    }

    fn peek_step(&mut self, ctrl: &ControlState, delta_ms: i64, now: Instant) {
        let base = self
            .peek_target
            .or_else(|| self.real_position(ctrl))
            .unwrap_or(0);
        self.peek_target = Some(self.clamp_target(base + delta_ms));
        self.peek_sent_at = None;
        self.show(now, Mode::Peek);
        self.last_activity = now;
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

    fn toggle_pause(&mut self, session: &mut UriSession<()>, now: Instant) {
        let result = if self.paused {
            session.request_play()
        } else {
            session.request_pause()
        };
        match result {
            Ok(()) => {
                self.paused = !self.paused;
                self.last_activity = now;
            }
            Err(_) => {
                self.set_note(
                    if self.paused {
                        "Try again"
                    } else {
                        "Couldn't pause"
                    },
                    now,
                );
            }
        }
        self.anim_until = now + Duration::from_millis(180);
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
                    "Try again"
                },
                now,
            );
        }
        self.show(now, Mode::Full);
    }

    fn open_picker(
        &mut self,
        kind: TrackKind,
        ctrl: &ControlState,
        session: &mut UriSession<()>,
        now: Instant,
    ) {
        let (empty, focus) = match kind {
            TrackKind::Audio => {
                if ctrl.audio_tracks.is_empty() {
                    self.set_note("No audio tracks listed for this stream", now);
                    return;
                }
                let current = ctrl.selected_audio.unwrap_or(0);
                (false, current.min(ctrl.audio_tracks.len() - 1))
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
                (false, current.min(ctrl.subtitle_tracks.len()))
            }
        };
        let _ = (empty, session);
        self.picker = Some(PickerState { kind, focus });
        self.show(now, Mode::Full);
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

    fn picker_apply(
        &mut self,
        picker: PickerState,
        ctrl: &ControlState,
        session: &mut UriSession<()>,
        now: Instant,
    ) {
        match picker.kind {
            TrackKind::Audio => {
                if let Err(_err) = session.request_select_audio(picker.focus) {
                    self.set_note("Couldn't change audio track", now);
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
        self.show(now, Mode::Full);
        self.last_activity = now;
    }

    fn flush_peek(&mut self, session: &mut UriSession<()>, now: Instant) {
        if let Some(target) = self.peek_target.take() {
            self.send_seek(target, session, now);
            self.peek_sent_at = Some(now);
            self.last_activity = now;
        }
    }

    /// Handle one remote key. Returns true when playback should stop.
    pub fn on_key(
        &mut self,
        key: RemoteKey,
        state: KeyState,
        session: &mut UriSession<()>,
        now: Instant,
    ) -> bool {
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

        let direction = match key {
            RemoteKey::Left => Some(-1i64),
            RemoteKey::Right => Some(1i64),
            _ => None,
        };
        let jump = match key {
            RemoteKey::Rewind => Some(-10_000i64),
            RemoteKey::FastForward => Some(30_000i64),
            _ => None,
        };

        // Settled (paused and left alone): OK plays at once; Back stops; other keys act hidden.
        let ctrl = session.control_state();
        if let Some(mut picker) = self.picker {
            match key {
                RemoteKey::Up => {
                    if picker.focus > 0 {
                        picker.focus -= 1;
                    }
                    self.picker = Some(picker);
                    self.last_activity = now;
                    self.dirty = true;
                }
                RemoteKey::Down => {
                    let rows = self.picker_rows(&ctrl);
                    if picker.focus + 1 < rows {
                        picker.focus += 1;
                    }
                    self.picker = Some(picker);
                    self.last_activity = now;
                    self.dirty = true;
                }
                RemoteKey::Ok => self.picker_apply(picker, &ctrl, session, now),
                RemoteKey::Back => {
                    self.picker = None;
                    self.last_activity = now;
                    self.dirty = true;
                }
                RemoteKey::Audio => self.open_picker(TrackKind::Audio, &ctrl, session, now),
                RemoteKey::Subtitles => self.open_picker(TrackKind::Subtitles, &ctrl, session, now),
                RemoteKey::Stop => return true,
                _ => {
                    self.last_activity = now;
                }
            }
            return false;
        }
        if key == RemoteKey::Audio {
            self.open_picker(TrackKind::Audio, &ctrl, session, now);
            return false;
        }
        if key == RemoteKey::Subtitles {
            self.open_picker(TrackKind::Subtitles, &ctrl, session, now);
            return false;
        }
        if self.mode == Mode::Settled {
            if key == RemoteKey::Ok {
                self.note = None;
                self.explicit_pause(false, session, now);
                return false;
            }
            if key == RemoteKey::Back || key == RemoteKey::Stop {
                return true;
            }
            self.mode = Mode::Hidden;
        }

        if self.mode == Mode::Hidden {
            match key {
                RemoteKey::Back | RemoteKey::Stop => return true,
                RemoteKey::Ok | RemoteKey::Up => self.show(now, Mode::Full),
                RemoteKey::Down => self.show(now, Mode::Full),
                RemoteKey::PlayPause => {
                    self.mode = Mode::Full;
                    self.toggle_pause(session, now);
                    self.show(now, Mode::Full);
                }
                RemoteKey::Play => self.explicit_pause(false, session, now),
                RemoteKey::Pause => self.explicit_pause(true, session, now),
                RemoteKey::Left => self.peek_step(&ctrl, -10_000, now),
                RemoteKey::Right => self.peek_step(&ctrl, 30_000, now),
                RemoteKey::Rewind => self.peek_step(&ctrl, -10_000, now),
                RemoteKey::FastForward => self.peek_step(&ctrl, 30_000, now),
                _ => self.show(now, Mode::Full),
            }
            return false;
        }

        if self.mode == Mode::Peek {
            match key {
                RemoteKey::Left => self.peek_step(&ctrl, -10_000, now),
                RemoteKey::Right => self.peek_step(&ctrl, 30_000, now),
                RemoteKey::Rewind => self.peek_step(&ctrl, -10_000, now),
                RemoteKey::FastForward => self.peek_step(&ctrl, 30_000, now),
                RemoteKey::Ok => {
                    self.flush_peek(session, now);
                    self.show(now, Mode::Full);
                }
                RemoteKey::Back => {
                    self.peek_target = None;
                    self.peek_sent_at = None;
                    self.show(now, Mode::Hidden);
                }
                RemoteKey::PlayPause => {
                    self.flush_peek(session, now);
                    self.mode = Mode::Full;
                    self.toggle_pause(session, now);
                    self.show(now, Mode::Full);
                }
                RemoteKey::Play => self.explicit_pause(false, session, now),
                RemoteKey::Pause => self.explicit_pause(true, session, now),
                RemoteKey::Stop => return true,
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
                    self.scrub_target = None;
                    self.mode = Mode::Full;
                    self.focus = FOCUS_LINE;
                    self.last_key_focus = FOCUS_LINE;
                    self.last_activity = now;
                    self.dirty = true;
                }
                RemoteKey::Back => {
                    self.scrub_target = None;
                    self.mode = Mode::Full;
                    self.focus = FOCUS_LINE;
                    self.last_activity = now;
                    self.dirty = true;
                }
                RemoteKey::PlayPause => {
                    if let Some(target) = self.scrub_target.take() {
                        self.send_seek(target, session, now);
                    }
                    if self.paused {
                        let _ = session.request_play();
                        self.paused = false;
                    }
                    self.mode = Mode::Full;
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
                RemoteKey::Stop => return true,
                _ => {
                    self.last_activity = now;
                }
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

        // Full overlay.
        let ctrl = session.control_state();
        match key {
            RemoteKey::Back => {
                if self.note.is_some() {
                    self.note = None;
                    self.dirty = true;
                }
                self.show(now, Mode::Hidden);
            }
            RemoteKey::Stop => return true,
            RemoteKey::Ok => match self.focus {
                FOCUS_PLAY_PAUSE => self.toggle_pause(session, now),
                FOCUS_LINE => self.toggle_pause(session, now),
                FOCUS_BACK10 => {
                    let base = self.real_position(&ctrl).unwrap_or(0);
                    self.send_seek(self.clamp_target(base - 10_000), session, now);
                }
                FOCUS_FORWARD30 => {
                    let base = self.real_position(&ctrl).unwrap_or(0);
                    self.send_seek(self.clamp_target(base + 30_000), session, now);
                }
                FOCUS_AUDIO => self.open_picker(TrackKind::Audio, &ctrl, session, now),
                FOCUS_SUBTITLES => self.open_picker(TrackKind::Subtitles, &ctrl, session, now),
                _ => {}
            },
            RemoteKey::Left | RemoteKey::Right => {
                if self.focus == FOCUS_LINE {
                    self.begin_scrub(&ctrl, now);
                    self.scrub_by(direction.unwrap_or(0) * 10_000, now);
                    self.held = Some(Held {
                        key,
                        started: now,
                        next_repeat: now + Duration::from_millis(420),
                    });
                } else {
                    self.focus = if key == RemoteKey::Left {
                        match self.focus {
                            FOCUS_PLAY_PAUSE => FOCUS_BACK10,
                            FOCUS_FORWARD30 => FOCUS_PLAY_PAUSE,
                            FOCUS_AUDIO => FOCUS_FORWARD30,
                            FOCUS_SUBTITLES => FOCUS_AUDIO,
                            other => other,
                        }
                    } else {
                        match self.focus {
                            FOCUS_BACK10 => FOCUS_PLAY_PAUSE,
                            FOCUS_PLAY_PAUSE => FOCUS_FORWARD30,
                            FOCUS_FORWARD30 => FOCUS_AUDIO,
                            FOCUS_AUDIO => FOCUS_SUBTITLES,
                            FOCUS_SUBTITLES => FOCUS_SUBTITLES,
                            other => other,
                        }
                    };
                    if self.focus <= FOCUS_FORWARD30 {
                        self.last_key_focus = self.focus;
                    }
                    self.last_activity = now;
                    self.dirty = true;
                }
            }
            RemoteKey::Up => {
                self.focus = FOCUS_LINE;
                self.last_activity = now;
                self.dirty = true;
            }
            RemoteKey::Down => {
                if self.focus == FOCUS_LINE {
                    self.focus = self.last_key_focus.min(FOCUS_FORWARD30);
                    self.last_activity = now;
                    self.dirty = true;
                } else {
                    self.show(now, Mode::Hidden);
                }
            }
            RemoteKey::PlayPause => {
                self.toggle_pause(session, now);
                self.last_activity = now;
            }
            RemoteKey::Play => self.explicit_pause(false, session, now),
            RemoteKey::Pause => self.explicit_pause(true, session, now),
            RemoteKey::Rewind | RemoteKey::FastForward => {
                let delta = jump.unwrap_or(0);
                let base = self.real_position(&ctrl).unwrap_or(0);
                self.send_seek(self.clamp_target(base + delta), session, now);
                self.last_activity = now;
            }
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

    fn scrub_by(&mut self, delta_ms: i64, now: Instant) {
        let base = self.scrub_target.unwrap_or(0);
        self.scrub_target = Some(self.clamp_target(base + delta_ms));
        self.last_activity = now;
        self.dirty = true;
    }

    /// Advance timers, maybe send a pending Peek seek, and decide what this tick commits.
    pub fn tick(
        &mut self,
        now: Instant,
        ctrl: &ControlState,
        session: &mut UriSession<()>,
    ) -> Frame {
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
        } else {
            if self.loading_since.take().is_some() {
                self.loading_shown = false;
                self.loading_visible = false;
                self.dirty = true;
                if self.mode == Mode::Peek {
                    self.mode = Mode::Hidden;
                }
            }
        }
        // Settle a finished seek override.
        if let Some((target, at)) = self.override_target {
            let landed = ctrl
                .reported_position_ms
                .is_some_and(|pos| (pos - target).abs() <= 2000);
            if landed || now.duration_since(at) >= Duration::from_secs(3) {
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
        // Held direction repeat (Scrub and Peek only).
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
        // Peek: send 500 ms after the last step, hide 1.2 s after.
        if self.mode == Mode::Peek {
            if self.peek_target.is_some()
                && self.peek_sent_at.is_none()
                && now.duration_since(self.last_activity) >= PEEK_SEND
                && self.last_key_down.is_none()
            {
                self.flush_peek(session, now);
            }
            if self.peek_sent_at.is_some()
                && now.duration_since(self.last_activity) >= PEEK_HIDE
                && self.held.is_none()
            {
                self.mode = Mode::Hidden;
                self.dirty = true;
            }
        }
        // Auto-hide / auto-settle.
        let idle = now.duration_since(self.last_activity);
        if self.mode == Mode::Full
            && self.held.is_none()
            && self.last_key_down.is_none()
            && self.picker.is_none()
        {
            if self.paused && idle >= IDLE_PAUSED {
                self.show(now, Mode::Settled);
            } else if !self.paused && idle >= IDLE_PLAYING {
                self.mode = Mode::Hidden;
                self.dirty = true;
            }
        }
        if self.mode == Mode::Scrub && idle >= SCRUB_IDLE && self.held.is_none() {
            self.scrub_target = None;
            self.mode = Mode::Full;
            self.dirty = true;
        }

        if self.mode == Mode::Hidden {
            if self.drawn_any || self.dirty {
                self.dirty = false;
                return Frame::ClearOnce;
            }
            return Frame::Idle;
        }
        if self.loading_visible {
            // Keep the loading sweep animating while visible.
            self.dirty = true;
        }
        let sec = self.display_position(ctrl).map(|v| v / 1000);
        let animating = now < self.anim_until;
        if self.dirty || animating || sec != self.drawn_sec {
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
            paused: self.paused,
            focus: self.focus,
            title: &self.info.title,
            facts: &self.info.facts,
            elapsed_ms: self.display_position(ctrl),
            reported_ms: self.real_position(ctrl),
            // The media service's own reported length is authoritative and arrives a moment
            // after load; metadata runtime is only the fallback.
            duration_ms: ctrl.duration_ms.or(self.info.duration_ms),
            target_ms: self.display_position(ctrl),
            starting: !ctrl.ready,
            hdr: self.info.hdr,
            note: self.note.as_ref().map(|(text, _)| text.as_str()),
            tint: self.info.tint,
            audio_tracks: &ctrl.audio_tracks,
            subtitle_tracks: &ctrl.subtitle_tracks,
            selected_audio: ctrl.selected_audio,
            selected_subtitle: ctrl.selected_subtitle,
            subtitles_enabled: ctrl.subtitles_enabled,
            picker: self.picker.map(|picker| (picker.kind, picker.focus)),
            buffered_end_ms: ctrl.buffered_end_ms,
            buffer_percent: ctrl.buffer_percent,
            loading: self.loading_visible,
            anim_ms: self.started.elapsed().as_millis() as u32,
        }
    }

    pub fn drawn(&mut self, ctrl: &ControlState) {
        self.drawn_any = self.mode != Mode::Hidden;
        self.drawn_sec = self.display_position(ctrl).map(|v| v / 1000);
        self.dirty = false;
    }

    /// Hide the overlay (playback stopping): the next tick commits one transparent frame.
    pub fn hide(&mut self) {
        self.mode = Mode::Hidden;
        self.note = None;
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
