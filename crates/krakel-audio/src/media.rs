use std::fmt;
use std::path::{Component, Path, PathBuf};

use crate::dsp::replay_gain::ReplayGain;
use crate::error::AudioError;

/// Where a local/sync track's bytes come from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrackOrigin {
    Local { path: PathBuf },
    Remote { url: String },
}

/// Request to play a local file or an HTTP Range stream.
#[derive(Clone)]
pub struct PlayRequest {
    pub local_id: String,
    pub origin: TrackOrigin,
    pub bearer_token: Option<String>,
    pub start_position_ms: u64,
    pub replay_gain: Option<ReplayGain>,
}

impl fmt::Debug for PlayRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PlayRequest")
            .field("local_id", &self.local_id)
            .field("origin", &self.origin)
            .field(
                "bearer_token",
                &self.bearer_token.as_ref().map(|_| "<redacted>"),
            )
            .field("start_position_ms", &self.start_position_ms)
            .field("replay_gain", &self.replay_gain)
            .finish()
    }
}

impl PlayRequest {
    pub fn local(local_id: impl Into<String>, path: impl Into<PathBuf>) -> Self {
        Self {
            local_id: local_id.into(),
            origin: TrackOrigin::Local { path: path.into() },
            bearer_token: None,
            start_position_ms: 0,
            replay_gain: None,
        }
    }

    pub fn remote(local_id: impl Into<String>, url: impl Into<String>) -> Self {
        Self {
            local_id: local_id.into(),
            origin: TrackOrigin::Remote { url: url.into() },
            bearer_token: None,
            start_position_ms: 0,
            replay_gain: None,
        }
    }

    /// Build a request for Krakel Sync's `/api/v1/tracks/{id}/audio` endpoint.
    pub fn sync_track(
        local_id: impl Into<String>,
        base_url: &str,
        track_id: &str,
        bearer_token: Option<&str>,
    ) -> Self {
        let mut request = Self::remote(local_id, sync_track_url(base_url, track_id));
        request.bearer_token = bearer_token.map(str::to_owned);
        request
    }

    pub fn with_bearer_token(mut self, token: Option<&str>) -> Self {
        self.bearer_token = token.map(str::to_owned);
        self
    }

    pub fn with_start_ms(mut self, start_position_ms: u64) -> Self {
        self.start_position_ms = start_position_ms;
        self
    }

    pub fn with_replay_gain(mut self, replay_gain: ReplayGain) -> Self {
        self.replay_gain = Some(replay_gain);
        self
    }

    pub fn is_remote(&self) -> bool {
        matches!(self.origin, TrackOrigin::Remote { .. })
    }
}

/// Join a relative path under one of the configured music directories.
pub fn resolve_music_path(music_dir: &Path, relative: &Path) -> Result<PathBuf, AudioError> {
    if relative.as_os_str().is_empty() {
        return Err(AudioError::InvalidRequest("empty music path".into()));
    }
    if relative.components().any(|component| {
        matches!(
            component,
            Component::ParentDir | Component::RootDir | Component::Prefix(_)
        )
    }) {
        return Err(AudioError::InvalidRequest(format!(
            "music path must stay inside MUSIC_DIR: {}",
            relative.display()
        )));
    }
    Ok(music_dir.join(relative))
}

/// Build the Krakel Sync track audio URL.
pub fn sync_track_url(base_url: &str, track_id: &str) -> String {
    format!(
        "{}/api/v1/tracks/{}/audio",
        base_url.trim_end_matches('/'),
        track_id
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_redacts_bearer_token() {
        let request =
            PlayRequest::remote("1", "http://127.0.0.1:8788/a").with_bearer_token(Some("secret"));
        let text = format!("{request:?}");
        assert!(!text.contains("secret"));
        assert!(text.contains("redacted"));
    }

    #[test]
    fn sync_url_and_request_builder() {
        let url = sync_track_url("http://127.0.0.1:8788/", "42");
        assert_eq!(url, "http://127.0.0.1:8788/api/v1/tracks/42/audio");
        let request = PlayRequest::sync_track("42", "http://127.0.0.1:8788", "42", Some("token"))
            .with_start_ms(1500);
        assert!(request.is_remote());
        assert_eq!(request.start_position_ms, 1500);
        assert_eq!(request.bearer_token.as_deref(), Some("token"));
    }

    #[test]
    fn music_path_rejects_traversal() {
        let base = Path::new("music");
        assert_eq!(
            resolve_music_path(base, Path::new("artist/song.flac")).unwrap(),
            base.join("artist/song.flac")
        );
        assert!(resolve_music_path(base, Path::new("../secret.flac")).is_err());
        assert!(resolve_music_path(base, Path::new("/abs.flac")).is_err());
        assert!(resolve_music_path(base, Path::new("")).is_err());
    }
}
