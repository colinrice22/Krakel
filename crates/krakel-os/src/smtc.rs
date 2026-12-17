//! System Media Transport Controls via `playwire`.
//!
//! Windows SMTC attaches to a window handle. When no handle is available the
//! bridge degrades to a no-op instead of failing the app.

use std::time::Duration;

use krakel_model::{Command, PlayerState, RepeatMode};
use playwire::{Capabilities, MediaControls, PlaybackState, PlayerConfig, Repeat};

use crate::identity::{AUMID, BRAND};
use crate::presence::spotify_track_url;

#[derive(Debug, thiserror::Error)]
pub enum SmtcError {
    #[error("SMTC requires a window handle on Windows")]
    MissingWindow,
    #[error("media controls unavailable: {0}")]
    Backend(String),
}

/// Platform-neutral action emitted by OS media controls.
#[derive(Debug, Clone, PartialEq)]
pub enum SmtcAction {
    TogglePlay,
    Play,
    Pause,
    Stop,
    Next,
    Prev,
    SeekTo(u64),
    SeekBy(i64),
    SetVolume(f32),
    SetShuffle(bool),
    SetRepeat(RepeatMode),
    GoTo(String),
    OpenUri(String),
    Raise,
    Quit,
}

pub fn map_event(event: playwire::Event) -> Option<SmtcAction> {
    use playwire::Event;
    let action = match event {
        Event::Play => SmtcAction::Play,
        Event::Pause => SmtcAction::Pause,
        Event::PlayPause => SmtcAction::TogglePlay,
        Event::Stop => SmtcAction::Stop,
        Event::Next => SmtcAction::Next,
        Event::Previous => SmtcAction::Prev,
        Event::SeekTo(position) => {
            SmtcAction::SeekTo(position.as_millis().min(u64::MAX as u128) as u64)
        }
        Event::SeekBy(seconds) => {
            let millis = if seconds.is_finite() {
                (seconds * 1000.0).round() as i64
            } else {
                0
            };
            SmtcAction::SeekBy(millis)
        }
        Event::SetVolume(volume) => SmtcAction::SetVolume((volume as f32).clamp(0.0, 1.0)),
        Event::SetShuffle(enabled) => SmtcAction::SetShuffle(enabled),
        Event::SetRepeat(mode) => SmtcAction::SetRepeat(match mode {
            Repeat::Off => RepeatMode::Off,
            Repeat::One => RepeatMode::Track,
            Repeat::All => RepeatMode::Context,
        }),
        Event::GoTo(id) => SmtcAction::GoTo(id),
        Event::OpenUri(uri) => SmtcAction::OpenUri(uri),
        Event::Raise => SmtcAction::Raise,
        Event::Quit => SmtcAction::Quit,
        _ => return None,
    };
    Some(action)
}

/// Convert an SMTC action into unified Krakel commands.
pub fn to_commands(action: &SmtcAction, current_position_ms: u64) -> Vec<Command> {
    match action {
        SmtcAction::TogglePlay => vec![Command::TogglePlay],
        SmtcAction::Play => vec![Command::Play],
        SmtcAction::Pause => vec![Command::Pause],
        SmtcAction::Stop => vec![Command::Seek { position_ms: 0 }, Command::Pause],
        SmtcAction::Next => vec![Command::Next],
        SmtcAction::Prev => vec![Command::Prev],
        SmtcAction::SeekTo(position_ms) => vec![Command::Seek {
            position_ms: *position_ms,
        }],
        SmtcAction::SeekBy(delta_ms) => {
            let target =
                (current_position_ms as i128 + *delta_ms as i128).clamp(0, u64::MAX as i128);
            vec![Command::Seek {
                position_ms: target as u64,
            }]
        }
        SmtcAction::SetVolume(volume) => vec![Command::SetVolume { volume: *volume }],
        SmtcAction::SetShuffle(enabled) => vec![Command::SetShuffle { enabled: *enabled }],
        SmtcAction::SetRepeat(mode) => vec![Command::SetRepeat { mode: *mode }],
        SmtcAction::GoTo(_) | SmtcAction::OpenUri(_) | SmtcAction::Raise | SmtcAction::Quit => {
            Vec::new()
        }
    }
}

/// Map unified player state into the `playwire` snapshot.
pub fn map_state(state: &PlayerState, now_ms: u64) -> PlaybackState {
    let wire_track = state.track.as_ref().map(|track| playwire::Track {
        id: track
            .uid
            .clone()
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| track.uri.clone()),
        title: track.title.clone(),
        artists: if track.artists.is_empty() {
            vec![track.artist_line()]
        } else {
            track.artists.clone()
        },
        album: track.album.clone().unwrap_or_default(),
        artwork_url: track.cover_url.clone().unwrap_or_default(),
        url: spotify_track_url(track).unwrap_or_default(),
    });
    let duration = state
        .track
        .as_ref()
        .filter(|track| track.duration_ms > 0)
        .map(|track| Duration::from_millis(track.duration_ms));
    let repeat = match state.repeat {
        RepeatMode::Off => Repeat::Off,
        RepeatMode::Context => Repeat::All,
        RepeatMode::Track => Repeat::One,
    };
    PlaybackState {
        track: wire_track,
        playing: state.is_playing,
        position: Duration::from_millis(state.current_position_ms(now_ms)),
        duration,
        volume: state.volume.clamp(0.0, 1.0) as f64,
        repeat,
        shuffle: state.shuffle,
        capabilities: Capabilities {
            can_go_next: !state.disallows.skipping_next,
            can_go_previous: !state.disallows.skipping_prev,
            can_seek: !state.disallows.seeking,
        },
    }
}

fn build_config(hwnd: Option<u64>) -> PlayerConfig {
    let mut config = PlayerConfig::new(BRAND)
        .app_media_id(AUMID)
        .desktop_entry("krakel")
        .track_id_prefix("/com/krakel/track");
    if let Some(hwnd) = hwnd {
        config = config.hwnd(hwnd);
    }
    config
}

fn start_controls(
    hwnd: Option<u64>,
    handler: impl Fn(SmtcAction) + Send + Sync + 'static,
) -> Result<MediaControls, SmtcError> {
    #[cfg(windows)]
    if hwnd.is_none() {
        return Err(SmtcError::MissingWindow);
    }
    MediaControls::new(build_config(hwnd), move |event| {
        if let Some(action) = map_event(event) {
            handler(action);
        }
    })
    .map_err(|error| SmtcError::Backend(error.to_string()))
}

/// Live SMTC owner. Requires a window handle on Windows.
pub struct SmtcControls {
    controls: MediaControls,
}

impl SmtcControls {
    pub fn new(
        hwnd: Option<u64>,
        handler: impl Fn(SmtcAction) + Send + Sync + 'static,
    ) -> Result<Self, SmtcError> {
        let controls = start_controls(hwnd, handler)?;
        Ok(Self { controls })
    }

    /// Safe fallback: returns `None` when SMTC is unavailable or has no window.
    pub fn try_start(
        hwnd: Option<u64>,
        handler: impl Fn(SmtcAction) + Send + Sync + 'static,
    ) -> Option<Self> {
        Self::new(hwnd, handler).ok()
    }

    pub fn publish(&mut self, state: &PlayerState, now_ms: u64) -> Result<(), SmtcError> {
        self.controls
            .set_state(&map_state(state, now_ms))
            .map_err(|error| SmtcError::Backend(error.to_string()))
    }

    pub fn detach(&mut self) {
        self.controls.detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use krakel_model::Track;

    fn playing_state() -> PlayerState {
        let mut state = PlayerState {
            track: Some(
                Track::new("spotify:track:abc123", "Song", vec!["Artist".into()])
                    .with_album("Album")
                    .with_duration_ms(200_000)
                    .with_cover("https://example.com/art.jpg"),
            ),
            position_ms: 10_000,
            timestamp_ms: 1_000,
            shuffle: true,
            repeat: RepeatMode::Context,
            volume: 0.5,
            ..PlayerState::default()
        };
        state.start_playing(1_000);
        state.disallows.skipping_next = true;
        state
    }

    #[test]
    fn maps_playing_state_with_interpolated_position_and_capabilities() {
        let state = playing_state();
        let wire = map_state(&state, 6_000);
        let track = wire.track.unwrap();
        assert_eq!(track.id, "spotify:track:abc123");
        assert_eq!(track.title, "Song");
        assert_eq!(track.artists, vec!["Artist".to_string()]);
        assert_eq!(track.album, "Album");
        assert_eq!(track.artwork_url, "https://example.com/art.jpg");
        assert_eq!(track.url, "https://open.spotify.com/track/abc123");
        assert!(wire.playing);
        assert_eq!(wire.position, Duration::from_millis(15_000));
        assert_eq!(wire.duration, Some(Duration::from_millis(200_000)));
        assert_eq!(wire.repeat, Repeat::All);
        assert!(wire.shuffle);
        assert_eq!(wire.volume, 0.5);
        assert!(!wire.capabilities.can_go_next);
        assert!(wire.capabilities.can_go_previous);
        assert!(wire.capabilities.can_seek);
    }

    #[test]
    fn maps_local_track_and_repeat_track() {
        let mut state = PlayerState {
            track: Some(Track::local("7", "Tape", vec!["Me".into()])),
            repeat: RepeatMode::Track,
            is_playing: false,
            position_ms: 4_000,
            ..PlayerState::default()
        };
        let wire = map_state(&state, 99_000);
        let track = wire.track.unwrap();
        assert_eq!(track.id, "local:7");
        assert_eq!(track.artwork_url, "");
        assert_eq!(track.url, "");
        assert_eq!(wire.repeat, Repeat::One);
        assert!(!wire.playing);
        assert_eq!(wire.position, Duration::from_millis(4_000));
        assert_eq!(wire.duration, None);

        state.track = None;
        let empty = map_state(&state, 0);
        assert!(empty.track.is_none());
        assert_eq!(empty.repeat, Repeat::One);
    }

    #[test]
    fn maps_os_events_to_commands() {
        assert_eq!(
            map_event(playwire::Event::PlayPause),
            Some(SmtcAction::TogglePlay)
        );
        assert_eq!(map_event(playwire::Event::Next), Some(SmtcAction::Next));
        assert_eq!(
            map_event(playwire::Event::SeekBy(-10.0)),
            Some(SmtcAction::SeekBy(-10_000))
        );
        assert_eq!(
            map_event(playwire::Event::SetRepeat(Repeat::One)),
            Some(SmtcAction::SetRepeat(RepeatMode::Track))
        );
        assert_eq!(
            map_event(playwire::Event::SetRepeat(Repeat::All)),
            Some(SmtcAction::SetRepeat(RepeatMode::Context))
        );

        assert_eq!(
            to_commands(&SmtcAction::SeekBy(-2_000), 5_000),
            vec![Command::Seek { position_ms: 3_000 }]
        );
        assert_eq!(
            to_commands(&SmtcAction::SeekBy(-20_000), 5_000),
            vec![Command::Seek { position_ms: 0 }]
        );
        assert_eq!(
            to_commands(&SmtcAction::SetShuffle(true), 0),
            vec![Command::SetShuffle { enabled: true }]
        );
        assert!(to_commands(&SmtcAction::Raise, 0).is_empty());
    }

    #[test]
    fn stop_seeks_to_start_then_pauses() {
        assert_eq!(
            to_commands(&SmtcAction::Stop, 50_000),
            vec![Command::Seek { position_ms: 0 }, Command::Pause,]
        );
    }

    #[cfg(windows)]
    #[test]
    fn missing_window_falls_back_without_touching_winrt() {
        assert!(matches!(
            SmtcControls::new(None, |_| {}),
            Err(SmtcError::MissingWindow)
        ));
        assert!(SmtcControls::try_start(None, |_| {}).is_none());
    }

    #[test]
    #[ignore = "requires KRAKEL_SMTC_HWND and a live Windows SMTC session"]
    fn live_smtc_publish() {
        let hwnd = std::env::var("KRAKEL_SMTC_HWND")
            .ok()
            .and_then(|value| value.parse::<u64>().ok());
        let Ok(mut controls) = SmtcControls::new(hwnd, |_| {}) else {
            return;
        };
        let mut state = playing_state();
        let _ = controls.publish(&state, 0);
        state.pause(0);
        let _ = controls.publish(&state, 0);
    }
}
