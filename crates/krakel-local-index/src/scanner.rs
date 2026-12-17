use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use lofty::file::{AudioFile, TaggedFileExt};
use lofty::tag::{Accessor, ItemKey};

use crate::error::Result;
use crate::records::ScanReport;
use crate::util::{local_track_id, normalize_rel_path, now_rfc3339, sha256_file};
use crate::{LibraryStore, LocalTrack};

pub const AUDIO_EXTENSIONS: &[&str] = &[
    "mp3", "flac", "m4a", "aac", "ogg", "opus", "wav", "wv", "ape", "aiff", "aif",
];

/// Whether a path has a supported audio extension.
pub fn is_audio_path(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| {
            let lower = ext.to_ascii_lowercase();
            AUDIO_EXTENSIONS.contains(&lower.as_str())
        })
        .unwrap_or(false)
}

pub(crate) fn relative_to(root: &Path, path: &Path) -> String {
    match path.strip_prefix(root) {
        Ok(rel) => normalize_rel_path(rel),
        Err(_) => normalize_rel_path(path),
    }
}

/// Read one audio file with lofty and build a `LocalTrack` record.
pub fn extract_track(root: &Path, path: &Path) -> Result<Option<LocalTrack>> {
    if !is_audio_path(path) {
        return Ok(None);
    }
    let metadata = std::fs::metadata(path)?;
    if !metadata.is_file() {
        return Ok(None);
    }
    let rel_path = relative_to(root, path);
    let mtime = metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_secs())
        .unwrap_or(0);
    let content_sha256 = sha256_file(path)?;
    let stem = path
        .file_stem()
        .map(|value| value.to_string_lossy().to_string())
        .unwrap_or_else(|| rel_path.clone());

    let parsed = match lofty::read_from_path(path) {
        Ok(tagged) => {
            let duration_ms =
                u64::try_from(tagged.properties().duration().as_millis()).unwrap_or(u64::MAX);
            let has_artwork = tagged.tags().iter().any(|tag| tag.picture_count() > 0);
            let tag = tagged.primary_tag().or_else(|| tagged.first_tag());
            match tag {
                Some(tag) => {
                    let title = clean_text(tag.title().as_deref()).unwrap_or_else(|| stem.clone());
                    let artists = clean_text(tag.artist().as_deref())
                        .map(|value| split_artists(&value))
                        .unwrap_or_default();
                    let album = clean_text(tag.album().as_deref());
                    let album_artist = clean_text(tag.get_string(&ItemKey::AlbumArtist));
                    Parsed {
                        title,
                        artists,
                        album,
                        album_artist,
                        track_no: tag.track(),
                        disc_no: tag.disk(),
                        year: tag.year(),
                        duration_ms,
                        has_artwork,
                    }
                }
                None => Parsed {
                    title: stem,
                    duration_ms,
                    has_artwork,
                    ..Parsed::default()
                },
            }
        }
        Err(_) => Parsed {
            title: stem,
            ..Parsed::default()
        },
    };

    Ok(Some(LocalTrack {
        id: local_track_id(&rel_path),
        rel_path,
        title: parsed.title,
        artists: parsed.artists,
        album: parsed.album,
        album_artist: parsed.album_artist,
        track_no: parsed.track_no,
        disc_no: parsed.disc_no,
        year: parsed.year,
        duration_ms: parsed.duration_ms,
        has_artwork: parsed.has_artwork,
        content_sha256,
        mtime,
        remote_track_id: None,
        remote_audio_url: None,
        indexed_at: now_rfc3339(),
    }))
}

#[derive(Default)]
struct Parsed {
    title: String,
    artists: Vec<String>,
    album: Option<String>,
    album_artist: Option<String>,
    track_no: Option<u32>,
    disc_no: Option<u32>,
    year: Option<u32>,
    duration_ms: u64,
    has_artwork: bool,
}

fn clean_text(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned)
}

fn split_artists(value: &str) -> Vec<String> {
    value
        .split(';')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(ToOwned::to_owned)
        .collect()
}

fn collect_audio_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
    let mut entries: Vec<_> = std::fs::read_dir(dir)?
        .filter_map(|entry| entry.ok())
        .collect();
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let path = entry.path();
        let file_type = match entry.file_type() {
            Ok(file_type) => file_type,
            Err(_) => continue,
        };
        if file_type.is_dir() {
            collect_audio_files(&path, out)?;
        } else if file_type.is_file() && is_audio_path(&path) {
            out.push(path);
        }
    }
    Ok(())
}

fn same_scan_content(existing: &LocalTrack, scanned: &LocalTrack) -> bool {
    let mut candidate = scanned.clone();
    candidate.remote_track_id = existing.remote_track_id.clone();
    candidate.remote_audio_url = existing.remote_audio_url.clone();
    candidate.indexed_at = existing.indexed_at.clone();
    existing.content_eq(&candidate)
}

/// Scan `root` recursively, upserting new/changed tracks and pruning missing rows.
pub async fn scan_directory(store: &LibraryStore, root: impl AsRef<Path>) -> Result<ScanReport> {
    let root = root.as_ref();
    let mut files = Vec::new();
    collect_audio_files(root, &mut files)?;

    let existing: HashMap<String, LocalTrack> = store
        .list_local_tracks()
        .await?
        .into_iter()
        .map(|track| (track.rel_path.clone(), track))
        .collect();

    let mut seen = HashSet::new();
    let mut report = ScanReport::default();
    for path in files {
        let track = match extract_track(root, &path)? {
            Some(track) => track,
            None => continue,
        };
        seen.insert(track.rel_path.clone());
        match existing.get(&track.rel_path) {
            None => {
                report.added += 1;
                store.upsert_local_track(&track).await?;
            }
            Some(old) if same_scan_content(old, &track) => {}
            Some(_) => {
                report.updated += 1;
                store.upsert_local_track(&track).await?;
            }
        }
    }

    for rel_path in existing.keys() {
        if !seen.contains(rel_path) {
            store.remove_local_track_by_rel_path(rel_path).await?;
            report.removed += 1;
        }
    }
    report.total = store.count_local_tracks().await?;
    Ok(report)
}
