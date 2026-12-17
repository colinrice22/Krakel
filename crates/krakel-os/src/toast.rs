//! Native WinRT desktop toasts (no PowerShell spawning).

use krakel_model::PlayerState;

use crate::identity::AUMID;

#[derive(Debug, thiserror::Error)]
pub enum ToastError {
    #[error("toast backend unavailable: {0}")]
    Backend(String),
    #[error("native toasts are only supported on Windows")]
    Unsupported,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToastContent {
    pub title: String,
    pub line1: String,
    pub line2: Option<String>,
}

/// Track-change toast payload shared by Spotify, local, and sync tracks.
pub fn track_toast(state: &PlayerState) -> Option<ToastContent> {
    let track = state.track.as_ref()?;
    let title = if track.title.trim().is_empty() {
        "Krakel".to_string()
    } else {
        track.title.trim().to_string()
    };
    let album = track
        .album
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let line2 = match album {
        Some(album) => format!("{album} • {}", track.source.label()),
        None => track.source.label().to_string(),
    };
    Some(ToastContent {
        title,
        line1: track.artist_line(),
        line2: Some(line2),
    })
}

#[cfg(windows)]
pub fn show_toast(content: &ToastContent) -> Result<(), ToastError> {
    use tauri_winrt_notification::Toast;

    let mut toast = Toast::new(AUMID)
        .title(&content.title)
        .text1(&content.line1);
    if let Some(line2) = &content.line2 {
        toast = toast.text2(line2);
    }
    toast
        .show()
        .map_err(|error| ToastError::Backend(error.to_string()))
}

#[cfg(not(windows))]
pub fn show_toast(_content: &ToastContent) -> Result<(), ToastError> {
    Err(ToastError::Unsupported)
}

pub fn notify_track(state: &PlayerState) -> Result<bool, ToastError> {
    match track_toast(state) {
        Some(content) => {
            show_toast(&content)?;
            Ok(true)
        }
        None => Ok(false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use krakel_model::{AudioSource, Track};

    #[test]
    fn spotify_track_toast_includes_album_and_source() {
        let state = PlayerState {
            track: Some(
                Track::new("spotify:track:1", "Song", vec!["Artist".into()]).with_album("Album"),
            ),
            ..PlayerState::default()
        };
        let content = track_toast(&state).unwrap();
        assert_eq!(content.title, "Song");
        assert_eq!(content.line1, "Artist");
        assert_eq!(content.line2.as_deref(), Some("Album • SOLOIST"));
    }

    #[test]
    fn local_track_without_album_uses_source_label() {
        let state = PlayerState {
            track: Some(Track::local("9", "Tape", vec!["Me".into()])),
            source: AudioSource::Local,
            ..PlayerState::default()
        };
        let content = track_toast(&state).unwrap();
        assert_eq!(content.title, "Tape");
        assert_eq!(content.line1, "Me");
        assert_eq!(content.line2.as_deref(), Some("LOCAL"));
    }

    #[test]
    fn empty_title_and_missing_track_are_safe() {
        let state = PlayerState {
            track: Some(Track::new("local:1", "   ", vec![])),
            ..PlayerState::default()
        };
        let content = track_toast(&state).unwrap();
        assert_eq!(content.title, "Krakel");
        assert_eq!(content.line1, "Unknown Artist");
        assert!(track_toast(&PlayerState::default()).is_none());
    }

    #[test]
    #[ignore = "shows a real Windows desktop toast"]
    fn live_toast_display() {
        let content = ToastContent {
            title: "Krakel".into(),
            line1: "Toast backend check".into(),
            line2: Some("Ignored test".into()),
        };
        let _ = show_toast(&content);
    }
}
