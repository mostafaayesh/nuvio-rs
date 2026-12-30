//! Platform-neutral remote key vocabulary shared by the controller UI and every TV backend.
//!
//! Backends (`wayland.rs` for webOS today, a Tizen adapter later) decode their own evdev / key
//! codes into these values, so `controls.rs` never names a platform crate.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RemoteKey {
    Up,
    Down,
    Left,
    Right,
    Ok,
    Back,
    Home,
    Menu,
    Exit,
    Info,
    Setup,
    Red,
    Green,
    Yellow,
    Blue,
    ChannelUp,
    ChannelDown,
    VolumeUp,
    VolumeDown,
    Mute,
    PlayPause,
    Play,
    Pause,
    Stop,
    Rewind,
    FastForward,
    Record,
    Subtitles,
    Audio,
    Text,
    Search,
    Favorites,
    List,
    Backspace,
    Digit(u8),
    Unknown(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KeyState {
    Pressed,
    Released,
}

#[cfg(feature = "wayland")]
impl From<webos_wayland::RemoteKey> for RemoteKey {
    fn from(key: webos_wayland::RemoteKey) -> Self {
        use webos_wayland::RemoteKey as W;
        match key {
            W::Up => Self::Up,
            W::Down => Self::Down,
            W::Left => Self::Left,
            W::Right => Self::Right,
            W::Ok => Self::Ok,
            W::Back => Self::Back,
            W::Home => Self::Home,
            W::Menu => Self::Menu,
            W::Exit => Self::Exit,
            W::Info => Self::Info,
            W::Setup => Self::Setup,
            W::Red => Self::Red,
            W::Green => Self::Green,
            W::Yellow => Self::Yellow,
            W::Blue => Self::Blue,
            W::ChannelUp => Self::ChannelUp,
            W::ChannelDown => Self::ChannelDown,
            W::VolumeUp => Self::VolumeUp,
            W::VolumeDown => Self::VolumeDown,
            W::Mute => Self::Mute,
            W::PlayPause => Self::PlayPause,
            W::Play => Self::Play,
            W::Pause => Self::Pause,
            W::Stop => Self::Stop,
            W::Rewind => Self::Rewind,
            W::FastForward => Self::FastForward,
            W::Record => Self::Record,
            W::Subtitles => Self::Subtitles,
            W::Audio => Self::Audio,
            W::Text => Self::Text,
            W::Search => Self::Search,
            W::Favorites => Self::Favorites,
            W::List => Self::List,
            W::Backspace => Self::Backspace,
            W::Digit(digit) => Self::Digit(digit),
            W::Unknown(code) => Self::Unknown(code),
        }
    }
}

#[cfg(feature = "wayland")]
impl From<webos_wayland::KeyState> for KeyState {
    fn from(state: webos_wayland::KeyState) -> Self {
        match state {
            webos_wayland::KeyState::Pressed => Self::Pressed,
            webos_wayland::KeyState::Released => Self::Released,
        }
    }
}
