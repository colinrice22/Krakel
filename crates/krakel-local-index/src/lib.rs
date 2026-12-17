//! Pure Rust local audio library index.
//!
//! Scans `MUSIC_DIR` with `lofty`, watches for changes with `notify`, and
//! persists local tracks, mixtapes, clips, history, and iOS sync state in SQLite.

mod clips;
mod db;
mod error;
mod history;
mod ios_sync;
mod matcher;
mod mixtape;
mod records;
mod scanner;
mod store;
mod types;
mod util;
mod watcher;

pub use db::LibraryStore;
pub use error::{IndexError, Result};
pub use matcher::{normalize_artist, normalize_title};
pub use records::{
    HistoryStats, IosSyncDiff, IosSyncRecord, KrakelMixtapeFile, ScanReport, TopArtist, TopTrack,
    KRAKEL_MIXTAPE_FORMAT,
};
pub use scanner::{extract_track, is_audio_path, scan_directory, AUDIO_EXTENSIONS};
pub use types::{LocalIndex, LocalTrack};
pub use util::{flat_ios_filename, local_track_id};
pub use watcher::{apply_fs_event, LibraryWatcher};
