//! Playback controls overlay: a Lamplight bottom bar drawn on the app surface above the
//! Starfish hardware video plane, driven by the Magic Remote while a stream is playing.
//!
//! The loop in `s2.rs` calls [`Overlay::on_key`] for every remote key and repaints only while
//! the overlay is visible (plus one transparent frame when it hides).

use std::time::{Duration, Instant};

use nuvio_play_uri::uriprobe_drive::UriSession;
use webos_wayland::{KeyState, RemoteKey};

const IDLE_HIDE: Duration = Duration::from_secs(4);

const FOCUS_PLAY_PAUSE: usize = 1;
const FOCUS_BACK10: usize = 0;
const FOCUS_FORWARD30: usize = 2;

pub struct Overlay {
    pub visible: bool,
    pub focus: usize,
    shown_at: Instant,
    pub paused: bool,
    pub note: Option<String>,
    note_until: Option<Instant>,
    /// The last frame committed was the visible overlay (so hiding must clear once).
    pub drawn_visible: bool,
    pub dirty: bool,
}

impl Default for Overlay {
    fn default() -> Self {
        Self {
            visible: true,
            focus: FOCUS_PLAY_PAUSE,
            shown_at: Instant::now(),
            paused: false,
            note: None,
            note_until: None,
            drawn_visible: false,
            dirty: true,
        }
    }
}

impl Overlay {
    pub fn new() -> Self {
        Self::default()
    }

    fn show(&mut self, now: Instant) {
        self.visible = true;
        self.shown_at = now;
        self.dirty = true;
    }

    fn flash_note(&mut self, text: impl Into<String>, now: Instant) {
        self.note = Some(text.into());
        self.note_until = Some(now + Duration::from_millis(900));
    }

    /// Handle one remote key press. Returns true when playback should stop.
    pub fn on_key(
        &mut self,
        key: RemoteKey,
        state: KeyState,
        session: &mut UriSession<()>,
        now: Instant,
    ) -> bool {
        if state != KeyState::Pressed {
            return false;
        }
        match key {
            RemoteKey::Back => {
                if self.visible {
                    self.visible = false;
                    self.note = None;
                    self.dirty = true;
                    false
                } else {
                    true
                }
            }
            RemoteKey::Ok => {
                if !self.visible || now.duration_since(self.shown_at) < Duration::from_millis(120) {
                    self.show(now);
                } else {
                    self.activate(session, now);
                }
                false
            }
            RemoteKey::Left => {
                if self.visible {
                    self.focus = self.focus.saturating_sub(1);
                } else {
                    self.seek(session, -10_000, now);
                }
                self.show(now);
                false
            }
            RemoteKey::Right => {
                if self.visible {
                    self.focus = (self.focus + 1).min(2);
                } else {
                    self.seek(session, 30_000, now);
                }
                self.show(now);
                false
            }
            RemoteKey::PlayPause => {
                self.toggle_pause(session, now);
                self.show(now);
                false
            }
            RemoteKey::Play => {
                let _ = session.request_play();
                self.paused = false;
                self.show(now);
                false
            }
            RemoteKey::Pause => {
                let _ = session.request_pause();
                self.paused = true;
                self.show(now);
                false
            }
            RemoteKey::Rewind => {
                self.seek(session, -10_000, now);
                self.show(now);
                false
            }
            RemoteKey::FastForward => {
                self.seek(session, 30_000, now);
                self.show(now);
                false
            }
            RemoteKey::Stop => true,
            _ => {
                self.show(now);
                false
            }
        }
    }

    fn activate(&mut self, session: &mut UriSession<()>, now: Instant) {
        match self.focus {
            FOCUS_BACK10 => self.seek(session, -10_000, now),
            FOCUS_PLAY_PAUSE => self.toggle_pause(session, now),
            FOCUS_FORWARD30 => self.seek(session, 30_000, now),
            _ => {}
        }
        self.show(now);
    }

    fn toggle_pause(&mut self, session: &mut UriSession<()>, now: Instant) {
        let result = if self.paused {
            session.request_play()
        } else {
            session.request_pause()
        };
        self.paused = !self.paused;
        match result {
            Ok(()) => self.flash_note(if self.paused { "Paused" } else { "Playing" }, now),
            Err(err) => self.flash_note(format!("Couldn't switch playback: {err}"), now),
        }
    }

    fn seek(&mut self, session: &mut UriSession<()>, delta_ms: i64, now: Instant) {
        let result = session.request_seek_by(delta_ms);
        match result {
            Ok(()) => {
                let text = if delta_ms >= 0 {
                    format!("+{} s", delta_ms / 1000)
                } else {
                    format!("{} s", delta_ms / 1000)
                };
                self.flash_note(text, now);
            }
            Err(err) => self.flash_note(format!("Couldn't seek: {err}"), now),
        }
    }

    /// Update visibility timers and return whether the overlay should be painted this tick.
    pub fn tick(&mut self, now: Instant) -> Frame {
        if let Some(until) = self.note_until {
            if now >= until {
                self.note = None;
                self.note_until = None;
                self.dirty = true;
            }
        }
        if self.visible && !self.paused && now.duration_since(self.shown_at) >= IDLE_HIDE {
            self.visible = false;
            self.note = None;
            self.dirty = true;
        }
        if self.visible {
            Frame::Draw
        } else if self.drawn_visible || self.dirty {
            Frame::ClearOnce
        } else {
            Frame::Idle
        }
    }

    pub fn drawn(&mut self) {
        self.drawn_visible = self.visible;
        self.dirty = false;
    }

    /// Hide the overlay (playback stopping): the next tick commits one transparent frame.
    pub fn hide(&mut self) {
        self.visible = false;
        self.note = None;
        self.note_until = None;
        self.dirty = true;
    }

    pub fn note_text(&self) -> Option<&str> {
        self.note.as_deref()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Frame {
    Draw,
    ClearOnce,
    Idle,
}
