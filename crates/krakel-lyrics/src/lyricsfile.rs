//! Targeted parser for LRCLIB's machine-generated Lyricsfile YAML
//! (`lines[].text`, `start_ms`, `words[].text`). Not a general YAML parser.

use crate::{LyricLine, LyricWord};

fn unyaml_scalar(v: &str) -> String {
    let s = v.trim();
    if s.len() >= 2 && s.starts_with('\'') && s.ends_with('\'') {
        return s[1..s.len() - 1].replace("''", "'");
    }
    if s.starts_with('"') {
        if let Ok(parsed) = serde_json::from_str::<String>(s) {
            return parsed;
        }
        let end = s.len().saturating_sub(1).max(1);
        return s[1..end].to_string();
    }
    s.to_string()
}

struct Draft {
    t: Option<u64>,
    text: String,
    words: Vec<LyricWord>,
}

fn flush_word(drafts: &mut [Draft], cur: Option<usize>, cur_word: &mut Option<LyricWord>) {
    if let (Some(idx), Some(word)) = (cur, cur_word.take()) {
        if let Some(draft) = drafts.get_mut(idx) {
            draft.words.push(word);
        }
    }
}

/// Parse Lyricsfile YAML into timestamped lines with per-word timings.
pub fn parse_lyricsfile(text: &str) -> Vec<LyricLine> {
    let mut drafts: Vec<Draft> = Vec::new();
    let mut cur: Option<usize> = None;
    let mut cur_word: Option<LyricWord> = None;
    let mut in_lines = false;
    let mut in_words = false;

    for raw in text.lines() {
        if raw.starts_with("lines:") {
            in_lines = true;
            continue;
        }
        if !in_lines {
            continue;
        }
        if let Some(rest) = raw.strip_prefix("- text:") {
            flush_word(&mut drafts, cur, &mut cur_word);
            drafts.push(Draft {
                t: None,
                text: unyaml_scalar(rest),
                words: Vec::new(),
            });
            cur = Some(drafts.len() - 1);
            in_words = false;
            continue;
        }
        let Some(idx) = cur else { continue };
        let trimmed_start = raw.trim_start();
        if let Some(rest) = trimmed_start.strip_prefix("- text:") {
            if raw.starts_with(char::is_whitespace) {
                flush_word(&mut drafts, cur, &mut cur_word);
                cur_word = Some(LyricWord {
                    t: 0,
                    text: unyaml_scalar(rest),
                });
                in_words = true;
                continue;
            }
        }
        if let Some(rest) = trimmed_start.strip_prefix("start_ms:") {
            let value = rest.trim().parse::<u64>().unwrap_or(0);
            if in_words {
                if let Some(word) = cur_word.as_mut() {
                    word.t = value;
                }
            } else if let Some(draft) = drafts.get_mut(idx) {
                draft.t = Some(value);
            }
            continue;
        }
        if trimmed_start.starts_with("words:") {
            in_words = true;
            continue;
        }
        if trimmed_start.starts_with("end_ms:") || trimmed_start.starts_with("duration_ms:") {
            flush_word(&mut drafts, cur, &mut cur_word);
            in_words = false;
        }
    }
    flush_word(&mut drafts, cur, &mut cur_word);

    drafts
        .into_iter()
        .filter(|draft| !draft.text.is_empty() || !draft.words.is_empty())
        .map(|draft| LyricLine {
            t: draft.t,
            text: draft.text,
            words: draft.words,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_lines_and_words() {
        let yaml = "version: 1\nlines:\n- text: 'Hello world'\n  start_ms: 1000\n  words:\n    - text: \"Hello\"\n      start_ms: 1000\n    - text: world\n      start_ms: 1400\n  end_ms: 2000\n- text: Next line\n  start_ms: 3000\n";
        let lines = parse_lyricsfile(yaml);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].t, Some(1_000));
        assert_eq!(lines[0].text, "Hello world");
        assert_eq!(
            lines[0].words,
            vec![
                LyricWord {
                    t: 1_000,
                    text: "Hello".into()
                },
                LyricWord {
                    t: 1_400,
                    text: "world".into()
                },
            ]
        );
        assert_eq!(lines[1].t, Some(3_000));
        assert!(lines[1].words.is_empty());
    }

    #[test]
    fn unyaml_scalar_handles_quotes() {
        assert_eq!(unyaml_scalar("'it''s'"), "it's");
        assert_eq!(unyaml_scalar("\"a\\nb\""), "a\nb");
        assert_eq!(unyaml_scalar("plain"), "plain");
    }
}
