use serde::{Deserialize, Serialize};

use crate::types::AudioSource;

fn default_true() -> bool {
    true
}

/// Unified track metadata shared by Spotify/Soloist, local files, and Krakel Sync.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub uri: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uid: Option<String>,
    pub title: String,
    #[serde(default)]
    pub artists: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub artist_uris: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub album: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub album_uri: Option<String>,
    #[serde(default)]
    pub duration_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub liked: Option<bool>,
    #[serde(default)]
    pub is_local: bool,
    #[serde(default)]
    pub is_explicit: bool,
    #[serde(default = "default_true")]
    pub is_playable: bool,
    #[serde(default)]
    pub source: AudioSource,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_id: Option<String>,
}

impl Track {
    pub fn new(uri: impl Into<String>, title: impl Into<String>, artists: Vec<String>) -> Self {
        Self {
            uri: uri.into(),
            uid: None,
            title: title.into(),
            artists,
            artist_uris: Vec::new(),
            album: None,
            album_uri: None,
            duration_ms: 0,
            cover_url: None,
            liked: None,
            is_local: false,
            is_explicit: false,
            is_playable: true,
            source: AudioSource::Spotify,
            local_id: None,
        }
    }

    pub fn local(
        local_id: impl Into<String>,
        title: impl Into<String>,
        artists: Vec<String>,
    ) -> Self {
        let local_id = local_id.into();
        let mut track = Self::new(format!("local:{local_id}"), title, artists);
        track.is_local = true;
        track.source = AudioSource::Local;
        track.local_id = Some(local_id);
        track
    }

    pub fn artist_line(&self) -> String {
        if self.artists.is_empty() {
            "Unknown Artist".to_string()
        } else {
            self.artists.join(", ")
        }
    }

    pub fn format_duration(&self) -> String {
        format_ms(self.duration_ms)
    }

    pub fn is_liked(&self) -> bool {
        self.liked.unwrap_or(false)
    }

    pub fn with_duration_ms(mut self, duration_ms: u64) -> Self {
        self.duration_ms = duration_ms;
        self
    }

    pub fn with_album(mut self, album: impl Into<String>) -> Self {
        self.album = Some(album.into());
        self
    }

    pub fn with_cover(mut self, cover_url: impl Into<String>) -> Self {
        self.cover_url = Some(cover_url.into());
        self
    }

    pub fn with_liked(mut self, liked: bool) -> Self {
        self.liked = Some(liked);
        self
    }
}

/// Format milliseconds as `m:ss` or `h:mm:ss`.
pub fn format_ms(ms: u64) -> String {
    let total_seconds = ms / 1000;
    let hours = total_seconds / 3600;
    let minutes = (total_seconds % 3600) / 60;
    let seconds = total_seconds % 60;
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_spotify_track_with_helpers() {
        let track = Track::new(
            "spotify:track:abc",
            "Wockhardt",
            vec!["JACE!".into(), "Guest".into()],
        )
        .with_duration_ms(201_000)
        .with_album("Singles")
        .with_liked(true);

        assert_eq!(track.artist_line(), "JACE!, Guest");
        assert_eq!(track.format_duration(), "3:21");
        assert_eq!(track.album.as_deref(), Some("Singles"));
        assert!(track.is_liked());
        assert!(track.is_playable);
        assert_eq!(track.source, AudioSource::Spotify);
    }

    #[test]
    fn local_track_uses_local_source_and_prefix() {
        let track = Track::local("42", "Demo", vec!["Me".into()]);
        assert_eq!(track.uri, "local:42");
        assert!(track.is_local);
        assert_eq!(track.source, AudioSource::Local);
        assert_eq!(track.local_id.as_deref(), Some("42"));
    }

    #[test]
    fn missing_artists_render_placeholder() {
        let track = Track::new("spotify:track:x", "Untitled", vec![]);
        assert_eq!(track.artist_line(), "Unknown Artist");
    }

    #[test]
    fn formats_long_durations() {
        assert_eq!(format_ms(0), "0:00");
        assert_eq!(format_ms(59_999), "0:59");
        assert_eq!(format_ms(3_600_000), "1:00:00");
        assert_eq!(format_ms(3_723_000), "1:02:03");
    }

    #[test]
    fn deserializes_minimal_track_json() {
        let track: Track = serde_json::from_str(
            r#"{"uri":"spotify:track:1","title":"Song","artists":["A"],"duration_ms":1000}"#,
        )
        .unwrap();
        assert_eq!(track.title, "Song");
        assert_eq!(track.duration_ms, 1000);
        assert!(track.is_playable);
    }
}
