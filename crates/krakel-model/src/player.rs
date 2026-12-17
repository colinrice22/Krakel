use serde::{Deserialize, Serialize};

use crate::track::Track;
use crate::types::{AudioSource, RepeatMode};

/// Playback restrictions mirrored from SpotifyDeskController's shared protocol.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PlayerDisallows {
    pub seeking: bool,
    pub skipping_next: bool,
    pub skipping_prev: bool,
    pub toggling_shuffle: bool,
    pub toggling_repeat: bool,
    pub pausing: bool,
    pub resuming: bool,
}

impl PlayerDisallows {
    pub fn can_seek(&self) -> bool {
        !self.seeking
    }

    pub fn can_toggle_play(&self) -> bool {
        !self.pausing && !self.resuming
    }
}

/// Current playback context (playlist, album, collection, etc.).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaybackContext {
    pub uri: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
}

impl PlaybackContext {
    pub fn new(uri: impl Into<String>) -> Self {
        Self {
            uri: uri.into(),
            name: None,
            kind: None,
        }
    }

    pub fn is_collection(&self) -> bool {
        self.uri.contains(":collection")
    }
}

/// Unified player state for Soloist, local playback, and the S7 desk.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PlayerState {
    pub is_playing: bool,
    pub track: Option<Track>,
    pub position_ms: u64,
    pub timestamp_ms: u64,
    pub shuffle: bool,
    pub repeat: RepeatMode,
    pub volume: f32,
    pub disallows: PlayerDisallows,
    pub context: Option<PlaybackContext>,
    pub source: AudioSource,
    pub is_active: bool,
    pub fallback: bool,
}

impl Default for PlayerState {
    fn default() -> Self {
        Self {
            is_playing: false,
            track: None,
            position_ms: 0,
            timestamp_ms: 0,
            shuffle: false,
            repeat: RepeatMode::Off,
            volume: 1.0,
            disallows: PlayerDisallows::default(),
            context: None,
            source: AudioSource::Spotify,
            is_active: true,
            fallback: false,
        }
    }
}

impl PlayerState {
    /// Position at `now_ms`, interpolated while playing and clamped to duration.
    pub fn current_position_ms(&self, now_ms: u64) -> u64 {
        let duration = self.track.as_ref().map(|t| t.duration_ms).unwrap_or(0);
        let mut position = self.position_ms;
        if self.is_playing && now_ms > self.timestamp_ms {
            position = position.saturating_add(now_ms - self.timestamp_ms);
        }
        if duration > 0 {
            position.min(duration)
        } else {
            position
        }
    }

    pub fn progress(&self, now_ms: u64) -> f32 {
        let duration = self.track.as_ref().map(|t| t.duration_ms).unwrap_or(0);
        if duration == 0 {
            return 0.0;
        }
        (self.current_position_ms(now_ms) as f32 / duration as f32).clamp(0.0, 1.0)
    }

    pub fn is_liked(&self) -> bool {
        self.track.as_ref().map(Track::is_liked).unwrap_or(false)
    }

    pub fn set_volume(&mut self, volume: f32) {
        self.volume = if volume.is_finite() {
            volume.clamp(0.0, 1.0)
        } else {
            0.0
        };
    }

    pub fn start_playing(&mut self, timestamp_ms: u64) {
        self.is_playing = true;
        self.timestamp_ms = timestamp_ms;
    }

    pub fn pause(&mut self, now_ms: u64) {
        self.position_ms = self.current_position_ms(now_ms);
        self.is_playing = false;
        self.timestamp_ms = now_ms;
    }
}

/// Queue snapshot used by Mode A mini-drawer, Mode B, and Krakel Desk.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct QueueState {
    pub current: Option<Track>,
    pub upcoming: Vec<Track>,
    pub previous: Vec<Track>,
}

impl QueueState {
    pub fn new(current: Option<Track>, upcoming: Vec<Track>) -> Self {
        Self {
            current,
            upcoming,
            previous: Vec::new(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.current.is_none() && self.upcoming.is_empty()
    }

    pub fn total_len(&self) -> usize {
        usize::from(self.current.is_some()) + self.upcoming.len()
    }

    pub fn peek_next(&self) -> Option<&Track> {
        self.upcoming.first()
    }

    pub fn push_next(&mut self, track: Track) {
        self.upcoming.push(track);
    }

    pub fn advance(&mut self) -> Option<Track> {
        if self.upcoming.is_empty() {
            return None;
        }
        if let Some(previous) = self.current.take() {
            self.previous.push(previous);
        }
        let next = self.upcoming.remove(0);
        self.current = Some(next.clone());
        Some(next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(uri: &str, duration_ms: u64) -> Track {
        Track::new(uri, "Song", vec!["Artist".into()]).with_duration_ms(duration_ms)
    }

    #[test]
    fn interpolates_position_while_playing_and_clamps() {
        let mut state = PlayerState {
            track: Some(track("spotify:track:1", 100_000)),
            position_ms: 10_000,
            timestamp_ms: 1_000,
            ..PlayerState::default()
        };
        state.start_playing(1_000);
        assert_eq!(state.current_position_ms(1_000), 10_000);
        assert_eq!(state.current_position_ms(4_000), 13_000);
        assert_eq!(state.current_position_ms(500_000), 100_000);
        assert!((state.progress(51_000) - 0.6).abs() < 0.001);
    }

    #[test]
    fn paused_position_does_not_move() {
        let state = PlayerState {
            track: Some(track("spotify:track:1", 100_000)),
            position_ms: 25_000,
            timestamp_ms: 1_000,
            is_playing: false,
            ..PlayerState::default()
        };
        assert_eq!(state.current_position_ms(99_000), 25_000);
        assert_eq!(state.progress(99_000), 0.25);
    }

    #[test]
    fn pause_snapshots_current_position() {
        let mut state = PlayerState {
            track: Some(track("spotify:track:1", 100_000)),
            position_ms: 1_000,
            timestamp_ms: 1_000,
            is_playing: true,
            ..PlayerState::default()
        };
        state.pause(5_000);
        assert!(!state.is_playing);
        assert_eq!(state.position_ms, 5_000);
        assert_eq!(state.current_position_ms(50_000), 5_000);
    }

    #[test]
    fn volume_clamps_and_rejects_nan() {
        let mut state = PlayerState::default();
        state.set_volume(1.5);
        assert_eq!(state.volume, 1.0);
        state.set_volume(-0.2);
        assert_eq!(state.volume, 0.0);
        state.set_volume(f32::NAN);
        assert_eq!(state.volume, 0.0);
    }

    #[test]
    fn liked_and_context_helpers() {
        let mut state = PlayerState::default();
        assert!(!state.is_liked());
        state.track = Some(track("spotify:track:1", 1_000).with_liked(true));
        assert!(state.is_liked());
        let context = PlaybackContext::new("spotify:user:me:collection");
        assert!(context.is_collection());
    }

    #[test]
    fn queue_advances_and_tracks_history() {
        let mut queue = QueueState::new(
            Some(track("spotify:track:1", 1_000)),
            vec![
                track("spotify:track:2", 1_000),
                track("spotify:track:3", 1_000),
            ],
        );
        assert_eq!(queue.total_len(), 3);
        assert_eq!(queue.peek_next().unwrap().uri, "spotify:track:2");

        let next = queue.advance().unwrap();
        assert_eq!(next.uri, "spotify:track:2");
        assert_eq!(queue.current.as_ref().unwrap().uri, "spotify:track:2");
        assert_eq!(queue.previous.len(), 1);
        assert_eq!(queue.upcoming.len(), 1);

        assert!(queue.advance().is_some());
        assert!(queue.advance().is_none());
        assert!(!queue.is_empty());
    }

    #[test]
    fn deserializes_empty_state_with_defaults() {
        let state: PlayerState = serde_json::from_str("{}").unwrap();
        assert_eq!(state.volume, 1.0);
        assert!(state.is_active);
        assert_eq!(state.repeat, RepeatMode::Off);
    }
}
