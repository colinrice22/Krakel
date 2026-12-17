use krakel_model::{IosSyncStatus, Mixtape};
use serde::{Deserialize, Serialize};

pub const KRAKEL_MIXTAPE_FORMAT: &str = "krakel.mixtape";

/// Portable `.krakel` mixtape document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct KrakelMixtapeFile {
    pub format: String,
    pub version: u32,
    pub mixtape: Mixtape,
}

impl Default for KrakelMixtapeFile {
    fn default() -> Self {
        Self {
            format: KRAKEL_MIXTAPE_FORMAT.to_string(),
            version: 1,
            mixtape: Mixtape::default(),
        }
    }
}

impl KrakelMixtapeFile {
    pub fn new(mixtape: Mixtape) -> Self {
        Self {
            mixtape,
            ..Self::default()
        }
    }
}

/// Result counts for a full `MUSIC_DIR` scan.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScanReport {
    pub added: usize,
    pub updated: usize,
    pub removed: usize,
    pub total: usize,
}

/// Aggregated play for a track reference.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TopTrack {
    pub track_ref: String,
    pub title: String,
    pub artist: String,
    pub plays: u64,
    pub played_ms: u64,
}

/// Aggregated play for an artist name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TopArtist {
    pub artist: String,
    pub plays: u64,
    pub played_ms: u64,
}

/// Listening statistics derived from qualified plays.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryStats {
    pub total_plays: u64,
    pub total_listening_ms: u64,
    pub top_tracks: Vec<TopTrack>,
    pub top_artists: Vec<TopArtist>,
}

/// Persisted USB sync state for one local file on one iOS device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IosSyncRecord {
    pub device_udid: String,
    pub local_rel_path: String,
    pub flat_ios_filename: String,
    pub content_sha256: String,
    pub synced_at: Option<String>,
    pub status: IosSyncStatus,
}

/// Per-device pending/synced comparison between local library and device state.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct IosSyncDiff {
    pub pending: Vec<IosSyncRecord>,
    pub synced: Vec<IosSyncRecord>,
    /// Device state rows whose local file no longer exists (prune candidates).
    pub stale: Vec<IosSyncRecord>,
}
