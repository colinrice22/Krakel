use serde::{Deserialize, Serialize};

use crate::types::AudioSource;

/// A timestamped note anchored to a position inside a track.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TrackClip {
    pub id: String,
    pub track_ref: String,
    pub position_ms: u64,
    pub note: String,
    pub created_at: String,
}

/// Completed play record used for history, stats, and sync pruning.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PlayEvent {
    pub track_ref: String,
    pub source: AudioSource,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration_ms: u64,
    pub played_ms: u64,
    pub played_at: String,
}

impl Default for PlayEvent {
    fn default() -> Self {
        Self {
            track_ref: String::new(),
            source: AudioSource::Spotify,
            title: String::new(),
            artist: String::new(),
            album: String::new(),
            duration_ms: 0,
            played_ms: 0,
            played_at: String::new(),
        }
    }
}

impl PlayEvent {
    pub fn is_qualified(&self) -> bool {
        self.played_ms >= 30_000
    }
}

impl TrackClip {
    pub fn new(
        id: impl Into<String>,
        track_ref: impl Into<String>,
        position_ms: u64,
        note: impl Into<String>,
        created_at: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            track_ref: track_ref.into(),
            position_ms,
            note: note.into(),
            created_at: created_at.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_clip_with_fields() {
        let clip = TrackClip::new(
            "c1",
            "spotify:track:1",
            12_500,
            "Drop",
            "2026-12-17T00:00:00Z",
        );
        assert_eq!(clip.id, "c1");
        assert_eq!(clip.position_ms, 12_500);
        assert_eq!(clip.note, "Drop");
    }

    #[test]
    fn clip_roundtrips_json() {
        let clip = TrackClip::new("c1", "local:42", 0, "Intro", "2026-12-17T00:00:00Z");
        let json = serde_json::to_string(&clip).unwrap();
        let back: TrackClip = serde_json::from_str(&json).unwrap();
        assert_eq!(back, clip);
    }

    #[test]
    fn missing_clip_fields_default() {
        let clip: TrackClip = serde_json::from_str(r#"{"id":"c1"}"#).unwrap();
        assert_eq!(clip.position_ms, 0);
        assert!(clip.note.is_empty());
    }

    fn play_event() -> PlayEvent {
        PlayEvent {
            track_ref: "spotify:track:1".into(),
            source: AudioSource::Spotify,
            title: "Song".into(),
            artist: "Artist".into(),
            album: "Album".into(),
            duration_ms: 180_000,
            played_ms: 60_000,
            played_at: "2026-12-17T00:00:00Z".into(),
        }
    }

    #[test]
    fn qualified_play_threshold() {
        assert!(play_event().is_qualified());
        let mut short = play_event();
        short.played_ms = 29_999;
        assert!(!short.is_qualified());
    }

    #[test]
    fn play_event_roundtrips_json() {
        let value = play_event();
        let json = serde_json::to_string(&value).unwrap();
        let back: PlayEvent = serde_json::from_str(&json).unwrap();
        assert_eq!(back, value);
    }

    #[test]
    fn empty_play_event_defaults() {
        let empty: PlayEvent = serde_json::from_str("{}").unwrap();
        assert_eq!(empty.source, AudioSource::Spotify);
        assert_eq!(empty.duration_ms, 0);
        assert!(empty.title.is_empty());
    }
}
