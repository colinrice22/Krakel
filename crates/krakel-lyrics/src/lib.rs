//! Pure lyrics types and LRC parsing (LRCLIB / NetEase sources in Milestone 2).
//!
//! Cache shape follows SpotifyDeskController `lyrics.ts`: synced lines carry a
//! timestamp in ms, unsynced lines use `None`, and word timings are optional.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LyricWord {
    pub t: u64,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LyricLine {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub t: Option<u64>,
    pub text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub words: Vec<LyricWord>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LyricsResult {
    pub found: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    pub synced: bool,
    pub instrumental: bool,
    pub lines: Vec<LyricLine>,
}

impl LyricsResult {
    pub fn not_found() -> Self {
        Self::default()
    }

    pub fn instrumental(source: impl Into<String>) -> Self {
        Self {
            found: true,
            source: Some(source.into()),
            synced: false,
            instrumental: true,
            lines: Vec::new(),
        }
    }

    pub fn has_lines(&self) -> bool {
        !self.lines.is_empty()
    }

    /// Index of the active synced line at `position_ms`, or `None` if unsynced.
    pub fn active_line_index(&self, position_ms: u64) -> Option<usize> {
        if !self.synced || self.lines.is_empty() {
            return None;
        }
        let mut active = None;
        for (index, line) in self.lines.iter().enumerate() {
            match line.t {
                Some(t) if t <= position_ms => active = Some(index),
                Some(_) => break,
                None => return None,
            }
        }
        active
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn not_found_and_instrumental_shapes() {
        assert!(!LyricsResult::not_found().found);
        let instrumental = LyricsResult::instrumental("lrclib");
        assert!(instrumental.found);
        assert!(instrumental.instrumental);
        assert!(!instrumental.has_lines());
    }

    #[test]
    fn active_line_tracks_position() {
        let result = LyricsResult {
            found: true,
            source: Some("lrclib".into()),
            synced: true,
            instrumental: false,
            lines: vec![
                LyricLine {
                    t: Some(1_000),
                    text: "one".into(),
                    words: vec![],
                },
                LyricLine {
                    t: Some(5_000),
                    text: "two".into(),
                    words: vec![],
                },
            ],
        };
        assert_eq!(result.active_line_index(500), None);
        assert_eq!(result.active_line_index(1_000), Some(0));
        assert_eq!(result.active_line_index(4_999), Some(0));
        assert_eq!(result.active_line_index(9_000), Some(1));
    }

    #[test]
    fn unsynced_lyrics_have_no_active_line() {
        let result = LyricsResult {
            found: true,
            source: Some("netease".into()),
            synced: false,
            instrumental: false,
            lines: vec![LyricLine {
                t: None,
                text: "plain".into(),
                words: vec![],
            }],
        };
        assert_eq!(result.active_line_index(2_000), None);
    }
}
