use serde::{Deserialize, Serialize};

/// Indexed metadata for a single local audio file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LocalTrack {
    pub id: String,
    pub rel_path: String,
    pub title: String,
    pub artists: Vec<String>,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    pub track_no: Option<u32>,
    pub disc_no: Option<u32>,
    pub year: Option<u32>,
    pub duration_ms: u64,
    pub has_artwork: bool,
    pub content_sha256: String,
    pub mtime: u64,
    pub remote_track_id: Option<String>,
    pub remote_audio_url: Option<String>,
    pub indexed_at: String,
}

impl LocalTrack {
    pub fn artist_line(&self) -> String {
        if self.artists.is_empty() {
            "Unknown Artist".to_string()
        } else {
            self.artists.join(", ")
        }
    }

    /// Primary artist string stored in the flat `artist` column.
    pub fn artist(&self) -> String {
        self.artists.join("; ")
    }

    /// Whether two records describe the same file content and metadata.
    pub fn content_eq(&self, other: &Self) -> bool {
        self.id == other.id
            && self.rel_path == other.rel_path
            && self.title == other.title
            && self.artists == other.artists
            && self.album == other.album
            && self.album_artist == other.album_artist
            && self.track_no == other.track_no
            && self.disc_no == other.disc_no
            && self.year == other.year
            && self.duration_ms == other.duration_ms
            && self.has_artwork == other.has_artwork
            && self.content_sha256 == other.content_sha256
            && self.mtime == other.mtime
            && self.remote_track_id == other.remote_track_id
            && self.remote_audio_url == other.remote_audio_url
    }

    pub fn matches(&self, needle: &str) -> bool {
        let needle = needle.trim().to_lowercase();
        if needle.is_empty() {
            return true;
        }
        self.title.to_lowercase().contains(&needle)
            || self.artist_line().to_lowercase().contains(&needle)
            || self
                .album
                .as_deref()
                .map(|album| album.to_lowercase().contains(&needle))
                .unwrap_or(false)
    }
}

/// In-memory index helper (SQLite-backed storage lives in `LibraryStore`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalIndex {
    #[serde(default)]
    pub tracks: Vec<LocalTrack>,
}

impl LocalIndex {
    pub fn len(&self) -> usize {
        self.tracks.len()
    }

    pub fn is_empty(&self) -> bool {
        self.tracks.is_empty()
    }

    pub fn upsert(&mut self, track: LocalTrack) {
        match self
            .tracks
            .iter_mut()
            .find(|existing| existing.id == track.id)
        {
            Some(existing) => *existing = track,
            None => self.tracks.push(track),
        }
    }

    pub fn get(&self, id: &str) -> Option<&LocalTrack> {
        self.tracks.iter().find(|track| track.id == id)
    }

    pub fn search(&self, query: &str) -> Vec<&LocalTrack> {
        self.tracks
            .iter()
            .filter(|track| track.matches(query))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(id: &str, title: &str, artist: &str) -> LocalTrack {
        LocalTrack {
            id: id.into(),
            rel_path: format!("music/{title}.mp3"),
            title: title.into(),
            artists: vec![artist.into()],
            duration_ms: 1_000,
            ..Default::default()
        }
    }

    #[test]
    fn upsert_replaces_same_id() {
        let mut index = LocalIndex::default();
        index.upsert(track("1", "Old", "A"));
        index.upsert(track("1", "New", "B"));
        assert_eq!(index.len(), 1);
        assert_eq!(index.get("1").unwrap().title, "New");
    }

    #[test]
    fn search_is_case_insensitive_across_fields() {
        let mut index = LocalIndex::default();
        index.upsert(track("1", "Wockhardt", "JACE!"));
        index.upsert(track("2", "Other", "Nobody"));
        assert_eq!(index.search("wock").len(), 1);
        assert_eq!(index.search("jace").len(), 1);
        assert_eq!(index.search("").len(), 2);
        assert_eq!(index.search("zzz").len(), 0);
    }

    #[test]
    fn artist_line_and_content_equality() {
        let first = track("1", "Song", "Artist");
        let mut same = first.clone();
        same.indexed_at = "later".into();
        assert_eq!(first.artist_line(), "Artist");
        assert!(first.content_eq(&same));
        same.title = "Changed".into();
        assert!(!first.content_eq(&same));
        let empty = LocalTrack::default();
        assert_eq!(empty.artist_line(), "Unknown Artist");
    }
}
