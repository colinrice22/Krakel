use krakel_model::Track;

use crate::error::Result;
use crate::store::{row_to_local_track, TRACK_COLUMNS};
use crate::LibraryStore;
use crate::LocalTrack;

const TITLE_SUFFIXES: &[&str] = &[
    " - official audio",
    " - official video",
    " - official lyric video",
    " - lyric video",
    " - lyrics",
    " - audio",
    " - visualizer",
    " - remastered",
    " - remaster",
    " - radio edit",
    " - single version",
];

const FEATURE_MARKERS: &[&str] = &[" feat. ", " feat ", " ft. ", " ft ", " featuring "];

/// Normalize a track title for cross-source matching.
pub fn normalize_title(input: &str) -> String {
    let stripped = strip_brackets(input);
    let lowered = stripped.to_lowercase();
    let mut base = lowered.as_str();
    for suffix in TITLE_SUFFIXES {
        if let Some(index) = base.find(suffix) {
            base = &base[..index];
        }
    }
    for marker in FEATURE_MARKERS {
        if let Some(index) = base.find(marker) {
            base = &base[..index];
        }
    }
    sanitize(base)
}

/// Normalize a primary artist string for cross-source matching.
pub fn normalize_artist(input: &str) -> String {
    let stripped = strip_brackets(input);
    let lowered = stripped.to_lowercase();
    let mut base = lowered.as_str();
    for marker in FEATURE_MARKERS {
        if let Some(index) = base.find(marker) {
            base = &base[..index];
        }
    }
    for marker in ["&", ",", ";", " / ", " with "] {
        if let Some(index) = base.find(marker) {
            base = &base[..index];
        }
    }
    sanitize(base)
}

fn strip_brackets(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut paren_depth = 0usize;
    let mut bracket_depth = 0usize;
    for ch in input.chars() {
        match ch {
            '(' => paren_depth += 1,
            ')' => paren_depth = paren_depth.saturating_sub(1),
            '[' => bracket_depth += 1,
            ']' => bracket_depth = bracket_depth.saturating_sub(1),
            _ if paren_depth == 0 && bracket_depth == 0 => out.push(ch),
            _ => out.push(' '),
        }
    }
    out
}

fn sanitize(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut pending_space = false;
    for ch in input.chars() {
        if ch.is_alphanumeric() {
            if pending_space && !out.is_empty() {
                out.push(' ');
            }
            pending_space = false;
            for lower in ch.to_lowercase() {
                out.push(lower);
            }
        } else {
            pending_space = true;
        }
    }
    out
}

impl LibraryStore {
    /// Match a greyed-out Spotify track against indexed local files by normalized pair.
    pub async fn find_local_match(&self, artist: &str, title: &str) -> Result<Option<LocalTrack>> {
        let norm_artist = normalize_artist(artist);
        let norm_title = normalize_title(title);
        if norm_title.is_empty() {
            return Ok(None);
        }
        let sql = format!(
            "SELECT {TRACK_COLUMNS} FROM local_tracks
             WHERE norm_title = ? AND norm_artist = ?
             ORDER BY rel_path LIMIT 1"
        );
        let row = sqlx::query(&sql)
            .bind(&norm_title)
            .bind(&norm_artist)
            .fetch_optional(&self.pool)
            .await?;
        row.as_ref().map(row_to_local_track).transpose()
    }

    /// Match a unified `Track` (Spotify or unavailable) against local files.
    pub async fn find_local_match_for_track(&self, track: &Track) -> Result<Option<LocalTrack>> {
        let artist = track
            .artists
            .first()
            .map(String::as_str)
            .unwrap_or_default();
        self.find_local_match(artist, &track.title).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_feature_and_official_suffixes_and_punctuation() {
        assert_eq!(
            normalize_title("Wockhardt (feat. Guest) [Official Audio]"),
            "wockhardt"
        );
        assert_eq!(normalize_title("Song Name (Official Audio)"), "song name");
        assert_eq!(
            normalize_title("Don't Stop! - Official Audio"),
            "don t stop"
        );
        assert_eq!(normalize_artist("JACE! (feat. Guest)"), "jace");
        assert_eq!(normalize_artist("Artist A & Artist B"), "artist a");
        assert_eq!(normalize_artist("Artist A, Artist B"), "artist a");
    }

    #[test]
    fn normalizer_handles_case_and_whitespace() {
        assert_eq!(normalize_title("  HELLO   World  "), "hello world");
        assert_eq!(normalize_artist("THE  BAND"), "the band");
        assert_eq!(normalize_title(""), "");
    }
}
