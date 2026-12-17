//! Standard LRC (`[mm:ss.xx]`, `[offset:+/-ms]`), enhanced word-level LRC
//! (`<mm:ss.xx>word`), and plain-lyrics parsing.

use crate::{LyricLine, LyricWord, LyricsResult};

fn apply_offset(ms: i64, offset: i64) -> u64 {
    (ms + offset).max(0) as u64
}

/// Parse `[offset:+/-ms]` metadata lines.
fn parse_offset(line: &str) -> Option<i64> {
    let rest = line.strip_prefix('[')?;
    let close = rest.find(']')?;
    let inner = &rest[..close];
    let (key, value) = inner.split_once(':')?;
    if !key.trim().eq_ignore_ascii_case("offset") {
        return None;
    }
    value.trim().parse::<i64>().ok()
}

/// Parse `mm:ss`, `mm:ss.xxx` timestamps into milliseconds.
fn parse_stamp(inner: &str) -> Option<u64> {
    let (min_part, sec_part) = inner.trim().split_once(':')?;
    if min_part.is_empty() || min_part.len() > 3 || !min_part.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let (sec_str, frac_str) = match sec_part.split_once('.') {
        Some((sec, frac)) => (sec, Some(frac)),
        None => (sec_part, None),
    };
    if sec_str.len() != 2 || !sec_str.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let frac_ms = match frac_str {
        Some(frac) if (1..=3).contains(&frac.len()) => {
            if !frac.chars().all(|c| c.is_ascii_digit()) {
                return None;
            }
            format!("{frac:0<3}").parse::<u64>().ok()?
        }
        Some(_) => return None,
        None => 0,
    };
    let minutes = min_part.parse::<u64>().ok()?;
    let seconds = sec_str.parse::<u64>().ok()?;
    Some((minutes * 60 + seconds) * 1_000 + frac_ms)
}

/// Locate `[timestamp]` stamps as `(start, end_exclusive, ms)`.
fn scan_stamps(line: &str) -> Vec<(usize, usize, u64)> {
    let mut stamps = Vec::new();
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'[' {
            if let Some(rel) = line[i + 1..].find(']') {
                let close = i + 1 + rel;
                if let Some(ms) = parse_stamp(&line[i + 1..close]) {
                    stamps.push((i, close + 1, ms));
                    i = close + 1;
                    continue;
                }
            }
        }
        i += 1;
    }
    stamps
}

/// Split enhanced word tags (`<mm:ss.xx>word`) and strip all remaining tags.
fn parse_words(rest: &str) -> (Vec<(u64, String)>, String) {
    let mut words = Vec::new();
    let mut plain = String::new();
    let mut current_t: Option<u64> = None;
    let mut current_text = String::new();
    let mut i = 0;
    while i < rest.len() {
        let ch = rest[i..].chars().next().unwrap_or_default();
        if ch == '<' {
            if let Some(rel) = rest[i + 1..].find('>') {
                let inner = &rest[i + 1..i + 1 + rel];
                let end = i + 1 + rel + 1;
                if let Some(ms) = parse_stamp(inner) {
                    if let Some(t) = current_t {
                        words.push((t, current_text.trim().to_string()));
                    }
                    current_t = Some(ms);
                    current_text.clear();
                }
                i = end;
                continue;
            }
        }
        plain.push(ch);
        current_text.push(ch);
        i += ch.len_utf8();
    }
    if let Some(t) = current_t {
        words.push((t, current_text.trim().to_string()));
    }
    let words = words
        .into_iter()
        .filter(|(_, text)| !text.is_empty())
        .collect();
    (words, plain.trim().to_string())
}

fn is_credit_line(text: &str) -> bool {
    const CJK: &[&str] = &[
        "作词",
        "作曲",
        "制作人",
        "编曲",
        "混音",
        "母带",
        "录音",
        "和声",
        "吉他",
        "贝斯",
        "鼓",
        "键盘",
        "弦乐",
        "后期",
        "出品",
        "发行",
        "统筹",
        "监制",
        "策划",
        "文案",
        "推广",
        "歌手",
        "原唱",
        "填词",
        "谱曲",
        "合声",
        "念白",
    ];
    for prefix in CJK {
        if let Some(rest) = text.strip_prefix(prefix) {
            let rest = rest.trim_start();
            if rest.starts_with(':') || rest.starts_with('：') {
                return true;
            }
        }
    }
    let lower = text.to_ascii_lowercase();
    const EN: &[&str] = &[
        "lyrics", "music", "composed", "produced", "arranged", "written", "mixed", "recorded",
    ];
    for prefix in EN {
        if let Some(rest) = lower.strip_prefix(prefix) {
            if rest.starts_with(char::is_whitespace) {
                let rest = rest.trim_start();
                if rest.starts_with("by") || rest.starts_with("written") || rest.starts_with(':') {
                    return true;
                }
            }
        }
    }
    false
}

/// Parse LRC text into timestamped lines, dropping metadata and credit lines.
pub fn parse_lrc(text: &str) -> Vec<LyricLine> {
    let mut out = Vec::new();
    let mut offset: i64 = 0;
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(off) = parse_offset(line) {
            offset = off;
            continue;
        }
        let stamps = scan_stamps(line);
        let Some(last) = stamps.last() else {
            continue;
        };
        let (raw_words, text_part) = parse_words(line[last.1..].trim());
        if text_part.is_empty() || is_credit_line(&text_part) {
            continue;
        }
        let words: Vec<LyricWord> = raw_words
            .into_iter()
            .map(|(t, text)| LyricWord {
                t: apply_offset(t as i64, offset),
                text,
            })
            .collect();
        for (_, _, ms) in &stamps {
            out.push(LyricLine {
                t: Some(apply_offset(*ms as i64, offset)),
                text: text_part.clone(),
                words: words.clone(),
            });
        }
    }
    out.sort_by_key(|line| line.t.unwrap_or(0));
    out.retain(|line| !line.text.is_empty());
    out
}

/// Split plain (unsynced) lyrics into lines, preserving interior blank lines.
pub fn parse_plain_lyrics(text: &str) -> Vec<LyricLine> {
    let mut lines: Vec<String> = text.lines().map(|line| line.trim().to_string()).collect();
    while lines.first().is_some_and(|line| line.is_empty()) {
        lines.remove(0);
    }
    while lines.last().is_some_and(|line| line.is_empty()) {
        lines.pop();
    }
    lines
        .into_iter()
        .map(|text| LyricLine {
            t: None,
            text,
            words: Vec::new(),
        })
        .collect()
}

/// Build a normalized result from synced/plain sources.
pub(crate) fn to_result(
    source: &str,
    synced: Option<&str>,
    plain: Option<&str>,
    instrumental: bool,
) -> Option<LyricsResult> {
    if instrumental {
        return Some(LyricsResult::instrumental(source));
    }
    if let Some(synced) = synced.filter(|text| !text.trim().is_empty()) {
        let lines = parse_lrc(synced);
        if !lines.is_empty() {
            return Some(LyricsResult {
                found: true,
                source: Some(source.to_string()),
                synced: true,
                instrumental: false,
                lines,
            });
        }
    }
    if let Some(plain) = plain.filter(|text| !text.trim().is_empty()) {
        let lines = parse_plain_lyrics(plain);
        if !lines.is_empty() {
            return Some(LyricsResult {
                found: true,
                source: Some(source.to_string()),
                synced: false,
                instrumental: false,
                lines,
            });
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_standard_lrc_with_offset() {
        let lines = parse_lrc(
            "[ar:Artist]\n[offset:+500]\n[00:01.00]One\n[00:02.5]Two\n[00:03.123]Three\n",
        );
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0].t, Some(1_500));
        assert_eq!(lines[0].text, "One");
        assert_eq!(lines[1].t, Some(3_000));
        assert_eq!(lines[2].t, Some(3_623));
        assert!(lines.iter().all(|line| line.words.is_empty()));
    }

    #[test]
    fn negative_offset_clamps_and_multi_stamps_expand() {
        let lines = parse_lrc("[offset:-2000]\n[00:01.00]Early\n[00:10.00][00:20.00]Chorus\n");
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0].t, Some(0));
        assert_eq!(lines[1].t, Some(8_000));
        assert_eq!(lines[2].t, Some(18_000));
        assert_eq!(lines[2].text, "Chorus");
    }

    #[test]
    fn parses_enhanced_word_timestamps() {
        let lines = parse_lrc("[00:10.00]<00:10.00>Hello <00:10.50>world\n");
        assert_eq!(lines.len(), 1);
        let line = &lines[0];
        assert_eq!(line.t, Some(10_000));
        assert_eq!(line.text, "Hello world");
        assert_eq!(
            line.words,
            vec![
                LyricWord {
                    t: 10_000,
                    text: "Hello".into()
                },
                LyricWord {
                    t: 10_500,
                    text: "world".into()
                },
            ]
        );
        assert_eq!(
            line.word_at(10_499).map(|word| word.text.as_str()),
            Some("Hello")
        );
        assert_eq!(
            line.word_at(10_500).map(|word| word.text.as_str()),
            Some("world")
        );
    }

    #[test]
    fn enhanced_words_apply_offset() {
        let lines = parse_lrc("[offset:-250]\n[00:05.00]<00:05.00>Hey <00:05.40>you\n");
        assert_eq!(lines[0].t, Some(4_750));
        assert_eq!(lines[0].words[0].t, 4_750);
        assert_eq!(lines[0].words[1].t, 5_150);
        assert_eq!(lines[0].text, "Hey you");
    }

    #[test]
    fn skips_credits_and_metadata() {
        let lines = parse_lrc(
            "[ti:Song]\n[00:01.00]作词: Someone\n[00:02.00]Lyrics by Someone\n[00:03.00]Mixed by X\n[00:04.00]Real line\n",
        );
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].text, "Real line");
    }

    #[test]
    fn parses_plain_lyrics_preserving_interior_blank() {
        let lines = parse_plain_lyrics("\nFirst\n\nSecond\n\n");
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0].t, None);
        assert_eq!(lines[0].text, "First");
        assert_eq!(lines[1].text, "");
        assert_eq!(lines[2].text, "Second");
    }
}
