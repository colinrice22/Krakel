//! Discord Rich Presence activity formatting shared by Spotify and local tracks.

use krakel_model::{PlayerState, Track};
use serde_json::{json, Map, Value};

/// Discord `ActivityType::Listening`.
pub const ACTIVITY_TYPE_LISTENING: u8 = 2;
/// Discord's maximum character length for text fields.
pub const MAX_FIELD_CHARS: usize = 128;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscordButton {
    pub label: String,
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscordActivity {
    pub details: String,
    pub state: String,
    pub large_text: Option<String>,
    pub small_text: Option<String>,
    pub start_timestamp: Option<u64>,
    pub end_timestamp: Option<u64>,
    pub button: Option<DiscordButton>,
}

impl DiscordActivity {
    /// Discord IPC `activity` object with `type: Listening` (2).
    pub fn to_json(&self) -> Value {
        let mut activity = Map::new();
        activity.insert("type".into(), json!(ACTIVITY_TYPE_LISTENING));
        activity.insert("details".into(), json!(self.details));
        if !self.state.is_empty() {
            activity.insert("state".into(), json!(self.state));
        }
        let mut timestamps = Map::new();
        if let Some(start) = self.start_timestamp {
            timestamps.insert("start".into(), json!(start));
        }
        if let Some(end) = self.end_timestamp {
            timestamps.insert("end".into(), json!(end));
        }
        if !timestamps.is_empty() {
            activity.insert("timestamps".into(), Value::Object(timestamps));
        }
        let mut assets = Map::new();
        if let Some(large_text) = &self.large_text {
            assets.insert("large_text".into(), json!(large_text));
        }
        if let Some(small_text) = &self.small_text {
            assets.insert("small_text".into(), json!(small_text));
        }
        if !assets.is_empty() {
            activity.insert("assets".into(), Value::Object(assets));
        }
        if let Some(button) = &self.button {
            activity.insert(
                "buttons".into(),
                json!([{ "label": button.label, "url": button.url }]),
            );
        }
        Value::Object(activity)
    }
}

/// Trim and clamp a text field to Discord's 128-character limit.
pub fn truncate_field(value: &str, fallback: &str) -> String {
    let trimmed = value.trim();
    let source = if trimmed.is_empty() {
        fallback.trim()
    } else {
        trimmed
    };
    if source.chars().count() <= MAX_FIELD_CHARS {
        return source.to_string();
    }
    let mut out: String = source.chars().take(MAX_FIELD_CHARS - 1).collect();
    out.push('…');
    out
}

/// Public Spotify track URL for `spotify:track:<id>` URIs only.
pub fn spotify_track_url(track: &Track) -> Option<String> {
    let id = track.uri.strip_prefix("spotify:track:")?;
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric()) {
        return None;
    }
    Some(format!("https://open.spotify.com/track/{id}"))
}

/// Build a Listening activity for the current track, or `None` when idle.
pub fn format_activity(
    state: &PlayerState,
    now_ms: u64,
    now_unix_secs: u64,
) -> Option<DiscordActivity> {
    let track = state.track.as_ref()?;
    let details = truncate_field(&track.title, "Unknown Track");
    let state_line = truncate_field(&track.artist_line(), "Unknown Artist");
    let album = track
        .album
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| truncate_field(value, ""));
    let source_tag = format!("Krakel • {}", track.source.label());
    let (start_timestamp, end_timestamp) = if state.is_playing {
        let position_ms = state.current_position_ms(now_ms);
        let start = now_unix_secs.saturating_sub(position_ms / 1000);
        let end = (track.duration_ms > 0).then_some(start.saturating_add(track.duration_ms / 1000));
        (Some(start), end)
    } else {
        (None, None)
    };
    let button = spotify_track_url(track).map(|url| DiscordButton {
        label: "Open in Spotify".to_string(),
        url,
    });
    Some(DiscordActivity {
        details,
        state: state_line,
        large_text: album,
        small_text: Some(truncate_field(&source_tag, "")),
        start_timestamp,
        end_timestamp,
        button,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spotify_track() -> Track {
        Track::new(
            "spotify:track:4cOdK2wGLETKBW3PvgPWqT",
            "Never Gonna Give You Up",
            vec!["Rick Astley".into()],
        )
        .with_album("Whenever You Need Somebody")
        .with_duration_ms(213_000)
    }

    fn local_track() -> Track {
        let mut track = Track::local("42", "Tape Hiss", vec!["Colin".into()]);
        track.album = Some("Garage Demos".into());
        track.duration_ms = 180_000;
        track
    }

    #[test]
    fn spotify_playing_maps_all_fields_and_live_timestamps() {
        let mut state = PlayerState {
            track: Some(spotify_track()),
            position_ms: 10_000,
            timestamp_ms: 1_000,
            ..PlayerState::default()
        };
        state.start_playing(1_000);
        let activity = format_activity(&state, 6_000, 1_000_000).unwrap();

        assert_eq!(activity.details, "Never Gonna Give You Up");
        assert_eq!(activity.state, "Rick Astley");
        assert_eq!(
            activity.large_text.as_deref(),
            Some("Whenever You Need Somebody")
        );
        assert_eq!(activity.small_text.as_deref(), Some("Krakel • SOLOIST"));
        // Position = 10s + (6s - 1s) = 15s -> start = 1_000_000 - 15.
        assert_eq!(activity.start_timestamp, Some(999_985));
        assert_eq!(activity.end_timestamp, Some(1_000_198));
        let button = activity.button.as_ref().unwrap();
        assert_eq!(
            button.url,
            "https://open.spotify.com/track/4cOdK2wGLETKBW3PvgPWqT"
        );

        let json = activity.to_json();
        assert_eq!(json["type"], ACTIVITY_TYPE_LISTENING);
        assert_eq!(json["details"], "Never Gonna Give You Up");
        assert_eq!(json["state"], "Rick Astley");
        assert_eq!(json["timestamps"]["start"], 999_985);
        assert_eq!(json["timestamps"]["end"], 1_000_198);
        assert_eq!(json["assets"]["large_text"], "Whenever You Need Somebody");
        assert_eq!(json["assets"]["small_text"], "Krakel • SOLOIST");
        assert_eq!(json["buttons"][0]["label"], "Open in Spotify");
    }

    #[test]
    fn local_track_has_source_tag_and_no_spotify_button() {
        let state = PlayerState {
            track: Some(local_track()),
            is_playing: true,
            ..PlayerState::default()
        };
        let activity = format_activity(&state, 0, 500).unwrap();
        assert_eq!(activity.details, "Tape Hiss");
        assert_eq!(activity.state, "Colin");
        assert_eq!(activity.large_text.as_deref(), Some("Garage Demos"));
        assert_eq!(activity.small_text.as_deref(), Some("Krakel • LOCAL"));
        assert!(activity.button.is_none());
        assert_eq!(activity.start_timestamp, Some(500));
        assert_eq!(activity.end_timestamp, Some(680));
    }

    #[test]
    fn paused_track_omits_timestamps_and_unknown_duration_omits_end() {
        let mut state = PlayerState {
            track: Some(local_track()),
            is_playing: false,
            position_ms: 12_000,
            ..PlayerState::default()
        };
        let paused = format_activity(&state, 20_000, 100).unwrap();
        assert_eq!(paused.start_timestamp, None);
        assert_eq!(paused.end_timestamp, None);
        assert!(paused.to_json().get("timestamps").is_none());

        state.is_playing = true;
        state.timestamp_ms = 20_000;
        state.track.as_mut().unwrap().duration_ms = 0;
        let live = format_activity(&state, 20_000, 100).unwrap();
        assert_eq!(live.start_timestamp, Some(88));
        assert_eq!(live.end_timestamp, None);
    }

    #[test]
    fn truncates_long_fields_and_handles_missing_metadata() {
        let mut track = Track::new("local:x", "A".repeat(200), vec![]);
        track.source = krakel_model::AudioSource::Sync;
        let state = PlayerState {
            track: Some(track),
            ..PlayerState::default()
        };
        let activity = format_activity(&state, 0, 0).unwrap();
        assert_eq!(activity.details.chars().count(), MAX_FIELD_CHARS);
        assert!(activity.details.ends_with('…'));
        assert_eq!(activity.state, "Unknown Artist");
        assert_eq!(activity.small_text.as_deref(), Some("Krakel • SYNC"));
        assert!(format_activity(&PlayerState::default(), 0, 0).is_none());
    }

    #[test]
    fn only_valid_spotify_track_uris_get_buttons() {
        let valid = Track::new("spotify:track:abc123", "Song", vec!["A".into()]);
        assert_eq!(
            spotify_track_url(&valid).as_deref(),
            Some("https://open.spotify.com/track/abc123")
        );
        let local = Track::local("1", "Song", vec!["A".into()]);
        assert!(spotify_track_url(&local).is_none());
        let bad = Track::new("spotify:track:a/b", "Song", vec!["A".into()]);
        assert!(spotify_track_url(&bad).is_none());
    }
}
