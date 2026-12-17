//! Pure local audio library index (scanning happens in a later milestone).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalTrack {
    pub id: String,
    pub path: String,
    pub title: String,
    #[serde(default)]
    pub artists: Vec<String>,
    #[serde(default)]
    pub album: Option<String>,
    #[serde(default)]
    pub duration_ms: u64,
}

impl LocalTrack {
    pub fn artist_line(&self) -> String {
        if self.artists.is_empty() {
            "Unknown Artist".to_string()
        } else {
            self.artists.join(", ")
        }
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
            path: format!("C:/Music/{title}.mp3"),
            title: title.into(),
            artists: vec![artist.into()],
            album: None,
            duration_ms: 1_000,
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
}
