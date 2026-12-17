//! NetEase Cloud Music fallback provider: search then fetch synced lyric.

use reqwest::Client;
use serde::Deserialize;

use crate::http::{fetch_json, NETEASE_UA};
use crate::lrc::to_result;
use crate::scoring::{artist_score, duration_score, title_score};
use crate::service::LyricsQuery;
use crate::LyricsResult;

#[derive(Debug, Deserialize)]
struct SearchResponse {
    #[serde(default)]
    result: Option<SearchResult>,
}

#[derive(Debug, Deserialize)]
struct SearchResult {
    #[serde(default)]
    songs: Option<Vec<Song>>,
}

#[derive(Debug, Deserialize)]
struct Song {
    #[serde(default)]
    id: Option<u64>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    artists: Vec<Artist>,
    #[serde(default)]
    duration: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct Artist {
    #[serde(default)]
    name: Option<String>,
}

#[derive(Debug, Deserialize)]
struct LyricResponse {
    #[serde(default)]
    lrc: Option<LyricBody>,
}

#[derive(Debug, Deserialize)]
struct LyricBody {
    #[serde(default)]
    lyric: Option<String>,
}

fn headers() -> [(&'static str, &'static str); 2] {
    [
        ("Referer", "https://music.163.com/"),
        ("User-Agent", NETEASE_UA),
    ]
}

pub(crate) async fn lookup(
    client: &Client,
    base_url: &str,
    query: &LyricsQuery,
) -> Option<LyricsResult> {
    let base = base_url.trim_end_matches('/');
    let search_term = if query.artist.is_empty() {
        query.title.clone()
    } else {
        format!("{} {}", query.artist, query.title)
    };
    let search_params = [
        ("s", search_term),
        ("type", "1".to_string()),
        ("offset", "0".to_string()),
        ("limit", "10".to_string()),
    ];
    let value = fetch_json(
        client,
        &format!("{base}/api/search/get"),
        &search_params,
        &headers(),
    )
    .await?;
    let parsed: SearchResponse = serde_json::from_value(value).ok()?;
    let songs = parsed
        .result
        .and_then(|result| result.songs)
        .unwrap_or_default();

    let mut best: Option<(f64, u64)> = None;
    for song in &songs {
        let Some(id) = song.id.filter(|id| *id > 0) else {
            continue;
        };
        let artist = song
            .artists
            .iter()
            .filter_map(|artist| artist.name.as_deref())
            .filter(|name| !name.is_empty())
            .collect::<Vec<_>>()
            .join(", ");
        let duration_diff = if query.duration_ms > 0 {
            song.duration
                .filter(|duration| *duration > 0)
                .map(|duration| duration as f64 - query.duration_ms as f64)
        } else {
            None
        };
        let score = duration_score(duration_diff)
            + title_score(&query.title, song.name.as_deref().unwrap_or(""))
            + artist_score(&query.artist, &artist);
        if score < 60.0 {
            continue;
        }
        if best
            .as_ref()
            .is_none_or(|(best_score, _)| score > *best_score)
        {
            best = Some((score, id));
        }
    }
    let (_, id) = best?;

    let lyric_params = [
        ("id", id.to_string()),
        ("lv", "1".to_string()),
        ("kv", "1".to_string()),
        ("tv", "-1".to_string()),
        ("yv", "-1".to_string()),
    ];
    let value = fetch_json(
        client,
        &format!("{base}/api/song/lyric"),
        &lyric_params,
        &headers(),
    )
    .await?;
    let parsed: LyricResponse = serde_json::from_value(value).ok()?;
    let lrc = parsed
        .lrc
        .and_then(|body| body.lyric)
        .filter(|lyric| !lyric.trim().is_empty())?;
    to_result("netease", Some(&lrc), None, false)
}
