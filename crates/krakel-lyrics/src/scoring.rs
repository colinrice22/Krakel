//! Title/artist/duration normalization and candidate scoring ported from
//! SpotifyDeskController `lyrics.ts`.

fn fold_char(c: char) -> char {
    match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => 'a',
        'ç' | 'ć' | 'č' | 'ĉ' | 'ċ' => 'c',
        'ď' | 'đ' | 'ð' => 'd',
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => 'e',
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => 'g',
        'ĥ' | 'ħ' => 'h',
        'ì' | 'í' | 'î' | 'ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => 'i',
        'ĵ' => 'j',
        'ķ' => 'k',
        'ĺ' | 'ļ' | 'ľ' | 'ŀ' | 'ł' => 'l',
        'ñ' | 'ń' | 'ņ' | 'ň' => 'n',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ŏ' | 'ő' => 'o',
        'ŕ' | 'ŗ' | 'ř' => 'r',
        'ś' | 'ŝ' | 'ş' | 'š' => 's',
        'ţ' | 'ť' | 'ŧ' | 'þ' => 't',
        'ù' | 'ú' | 'û' | 'ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => 'u',
        'ŵ' => 'w',
        'ý' | 'ÿ' | 'ŷ' => 'y',
        'ź' | 'ż' | 'ž' => 'z',
        _ => c,
    }
}

/// Lowercase, strip Latin diacritics, and collapse non-alphanumerics to spaces.
pub fn norm(s: &str) -> String {
    let mut out = String::new();
    let mut pending_space = false;
    for ch in s.chars() {
        for lower in ch.to_lowercase() {
            let folded = fold_char(lower);
            if folded.is_ascii_alphanumeric() {
                if pending_space && !out.is_empty() {
                    out.push(' ');
                }
                pending_space = false;
                out.push(folded);
            } else {
                pending_space = true;
            }
        }
    }
    out
}

fn strip_brackets(s: &str) -> String {
    let mut out = String::new();
    let mut depth = 0usize;
    for ch in s.chars() {
        match ch {
            '(' | '（' | '[' | '【' => {
                depth += 1;
                out.push(' ');
            }
            ')' | '）' | ']' | '】' => {
                depth = depth.saturating_sub(1);
                out.push(' ');
            }
            _ if depth == 0 => out.push(ch),
            _ => {}
        }
    }
    out
}

/// Normalized title with parenthesized/bracketed qualifiers removed.
pub fn base_title(s: &str) -> String {
    norm(&strip_brackets(s))
}

pub fn title_score(a: &str, b: &str) -> f64 {
    let na = norm(a);
    let nb = norm(b);
    if !na.is_empty() && na == nb {
        return 40.0;
    }
    let ba = base_title(a);
    if !ba.is_empty() && ba == base_title(b) {
        return 38.0;
    }
    if !na.is_empty() && !nb.is_empty() && (na.contains(&nb) || nb.contains(&na)) {
        return 20.0;
    }
    0.0
}

pub fn artist_score(a: &str, b: &str) -> f64 {
    let na = norm(a);
    let nb = norm(b);
    if na.is_empty() || nb.is_empty() {
        return 0.0;
    }
    if na == nb {
        return 30.0;
    }
    if na.contains(&nb) || nb.contains(&na) {
        return 24.0;
    }
    let first_a = na.split(' ').next().unwrap_or("");
    let first_b = nb.split(' ').next().unwrap_or("");
    if !first_a.is_empty() && first_a == first_b {
        return 12.0;
    }
    0.0
}

pub fn duration_score(diff_ms: Option<f64>) -> f64 {
    let Some(diff) = diff_ms.filter(|d| d.is_finite()) else {
        return 0.0;
    };
    let seconds = diff.abs() / 1000.0;
    if seconds <= 2.0 {
        50.0
    } else if seconds <= 5.0 {
        32.0
    } else if seconds <= 15.0 {
        10.0
    } else {
        -seconds.min(40.0)
    }
}

/// Bucket duration into 5-second windows for stable cache keys.
pub fn duration_bucket(duration_ms: u64) -> u64 {
    duration_ms / 5_000
}

fn key_part(s: &str) -> String {
    let normalized = norm(s);
    if normalized.is_empty() {
        s.trim()
            .to_lowercase()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    } else {
        normalized
    }
}

/// Cache key: normalized `(artist, title, duration_bucket)`.
pub fn cache_key(artist: &str, title: &str, duration_ms: u64) -> String {
    format!(
        "{}|{}|{}",
        key_part(artist),
        key_part(title),
        duration_bucket(duration_ms)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn norm_folds_case_accents_and_punctuation() {
        assert_eq!(norm("  Björk — Jóga!! "), "bjork joga");
        assert_eq!(norm("D'Angelo (Live)"), "d angelo live");
        assert_eq!(norm("???"), "");
    }

    #[test]
    fn title_score_tiers() {
        assert_eq!(title_score("Blinding Lights", "blinding lights"), 40.0);
        assert_eq!(
            title_score("Blinding Lights", "Blinding Lights (Live)"),
            38.0
        );
        assert_eq!(title_score("Blinding Lights", "Blinding"), 20.0);
        assert_eq!(title_score("", "anything"), 0.0);
    }

    #[test]
    fn artist_score_tiers() {
        assert_eq!(artist_score("The Weeknd", "the weeknd"), 30.0);
        assert_eq!(artist_score("The Weeknd", "Weeknd"), 24.0);
        assert_eq!(artist_score("The Weeknd", "The Kid LAROI"), 12.0);
        assert_eq!(artist_score("The Weeknd", "Drake"), 0.0);
        assert_eq!(artist_score("", "Drake"), 0.0);
    }

    #[test]
    fn duration_score_tiers() {
        assert_eq!(duration_score(None), 0.0);
        assert_eq!(duration_score(Some(f64::NAN)), 0.0);
        assert_eq!(duration_score(Some(1_999.0)), 50.0);
        assert_eq!(duration_score(Some(-4_500.0)), 32.0);
        assert_eq!(duration_score(Some(15_000.0)), 10.0);
        assert_eq!(duration_score(Some(25_000.0)), -25.0);
        assert_eq!(duration_score(Some(90_000.0)), -40.0);
    }

    #[test]
    fn cache_key_buckets_duration_and_falls_back_to_raw() {
        assert_eq!(cache_key("Björk", "Jóga", 201_000), "bjork|joga|40");
        assert_eq!(cache_key("Artist", "Song", 204_999), "artist|song|40");
        assert_eq!(cache_key("Artist", "Song", 205_000), "artist|song|41");
        assert_eq!(cache_key("周杰伦", "晴天", 0), "周杰伦|晴天|0");
        assert_eq!(duration_bucket(4_999), 0);
        assert_eq!(base_title("Song (Remastered)"), "song");
    }
}
