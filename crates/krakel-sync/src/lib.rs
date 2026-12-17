//! Pure Krakel Sync manifest/file client types.
//!
//! Preserves SpotiSync's `/sync/manifest` and `/sync/file/{id}/{filename}`
//! endpoints and loopback port 8788 contract.

use serde::{Deserialize, Serialize};

pub mod client;
pub mod poller;
pub mod types;

pub use client::{
    KrakelSyncClient, SyncApiError, API_V1_PREFIX, JOBS_PATH, SEARCH_PATH, TRACKS_PATH,
};
pub use poller::{
    JobPoller, PollUpdate, PollerError, PollerState, FAST_POLL_INTERVAL, FAST_POLL_WINDOW,
    MAX_POLL_DURATION, SLOW_POLL_INTERVAL,
};
pub use types::{
    FinalizedTrack, JobAccepted, JobRequest, JobStatus, SearchCandidate, SearchMode, SyncJob,
    SyncService,
};

pub const DEFAULT_SYNC_BASE_URL: &str = "http://127.0.0.1:8788";
pub const SYNC_MANIFEST_PATH: &str = "/sync/manifest";
pub const SYNC_FILE_PREFIX: &str = "/sync/file";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncTrack {
    pub id: String,
    pub filename: String,
    pub url: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    #[serde(default)]
    pub tracks: Vec<SyncTrack>,
}

impl Manifest {
    pub fn len(&self) -> usize {
        self.tracks.len()
    }

    pub fn is_empty(&self) -> bool {
        self.tracks.is_empty()
    }

    pub fn find(&self, id: &str) -> Option<&SyncTrack> {
        self.tracks.iter().find(|track| track.id == id)
    }

    pub fn filenames(&self) -> Vec<&str> {
        self.tracks
            .iter()
            .map(|track| track.filename.as_str())
            .collect()
    }
}

/// Resolve a manifest file URL against a base URL when the server sent a path.
pub fn resolve_file_url(base_url: &str, url: &str) -> String {
    if url.starts_with("http://") || url.starts_with("https://") {
        url.to_string()
    } else {
        format!("{}{}", base_url.trim_end_matches('/'), url)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sync_manifest() {
        let manifest: Manifest = serde_json::from_str(
            r#"{"tracks":[{"id":"abc","filename":"A - B.mp3","url":"/sync/file/abc/A%20-%20B.mp3"}]}"#,
        )
        .unwrap();
        assert_eq!(manifest.len(), 1);
        assert_eq!(manifest.find("abc").unwrap().filename, "A - B.mp3");
        assert!(manifest.find("missing").is_none());
    }

    #[test]
    fn resolves_relative_and_absolute_urls() {
        assert_eq!(
            resolve_file_url("http://127.0.0.1:8788/", "/sync/file/1/x.mp3"),
            "http://127.0.0.1:8788/sync/file/1/x.mp3"
        );
        assert_eq!(
            resolve_file_url("http://127.0.0.1:8788", "https://cdn.example/x.mp3"),
            "https://cdn.example/x.mp3"
        );
    }

    #[test]
    fn empty_manifest_defaults() {
        let manifest: Manifest = serde_json::from_str("{}").unwrap();
        assert!(manifest.is_empty());
    }
}
