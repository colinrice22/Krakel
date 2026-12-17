//! LRCLIB provider: exact `/api/get` lookup, then scored `/api/search`.

use reqwest::Client;
use serde::Deserialize;

use crate::http::{fetch_json, LRCLIB_UA};
use crate::lrc::to_result;
use crate::lyricsfile::parse_lyricsfile;
use crate::scoring::{artist_score, duration_score, title_score};
use crate::service::LyricsQuery;
use crate::LyricsResult;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Record {
    #[serde(default)]
    track_name: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    artist_name: Option<String>,
    #[serde(default)]
    duration: Option<f64>,
    #[serde(default)]
    synced_lyrics: Option<String>,
    #[serde(default)]
    plain_lyrics: Option<String>,
    #[serde(default)]
    instrumental: Option<bool>,
    #[serde(default)]
    has_word_sync: Option<bool>,
    #[serde(default)]
    lyricsfile: Option<String>,
}

fn has_text(value: Option<&str>) -> bool {
    value.is_some_and(|text| !text.is_empty())
}

fn record_to_result(rec: &Record) -> Option<LyricsResult> {
    if rec.instrumental.unwrap_or(false) {
        return Some(LyricsResult::instrumental("lrclib"));
    }
    if rec.has_word_sync.unwrap_or(false) {
        if let Some(text) = rec.lyricsfile.as_deref() {
            let lines = parse_lyricsfile(text);
            if !lines.is_empty() {
                return Some(LyricsResult {
                    found: true,
                    source: Some("lrclib".into()),
                    synced: true,
                    instrumental: false,
                    lines,
                });
            }
        }
    }
    to_result(
        "lrclib",
        rec.synced_lyrics.as_deref(),
        rec.plain_lyrics.as_deref(),
        false,
    )
}

async fn exact_lookup(client: &Client, base: &str, query: &LyricsQuery) -> Option<LyricsResult> {
    let mut params: Vec<(&str, String)> = vec![("track_name", query.title.clone())];
    if !query.artist.is_empty() {
        params.push(("artist_name", query.artist.clone()));
    }
    if let Some(album) = query.album.as_deref().filter(|album| !album.is_empty()) {
        params.push(("album_name", album.to_string()));
    }
    if query.duration_ms > 0 {
        params.push(("duration", ((query.duration_ms + 500) / 1_000).to_string()));
    }
    let headers = [("User-Agent", LRCLIB_UA)];
    let value = fetch_json(client, &format!("{base}/api/get"), &params, &headers).await?;
    let rec: Record = serde_json::from_value(value).ok()?;
    let has_payload = has_text(rec.synced_lyrics.as_deref())
        || has_text(rec.plain_lyrics.as_deref())
        || rec.instrumental.unwrap_or(false)
        || has_text(rec.lyricsfile.as_deref());
    if !has_payload {
        return None;
    }
    record_to_result(&rec)
}

async fn search_lookup(client: &Client, base: &str, query: &LyricsQuery) -> Option<LyricsResult> {
    let search_term = if query.artist.is_empty() {
        query.title.clone()
    } else {
        format!("{} {}", query.artist, query.title)
    };
    let headers = [("User-Agent", LRCLIB_UA)];
    let value = fetch_json(
        client,
        &format!("{base}/api/search"),
        &[("q", search_term)],
        &headers,
    )
    .await?;
    let hits = value.as_array()?;
    let mut best: Option<(f64, LyricsResult)> = None;
    for hit in hits.iter().take(12) {
        let Ok(rec) = serde_json::from_value::<Record>(hit.clone()) else {
            continue;
        };
        let has_payload = has_text(rec.synced_lyrics.as_deref())
            || has_text(rec.plain_lyrics.as_deref())
            || rec.instrumental.unwrap_or(false)
            || has_text(rec.lyricsfile.as_deref());
        if !has_payload {
            continue;
        }
        let duration_diff = if query.duration_ms > 0 {
            rec.duration
                .map(|seconds| seconds * 1_000.0 - query.duration_ms as f64)
        } else {
            None
        };
        let track_name = rec
            .track_name
            .clone()
            .or_else(|| rec.name.clone())
            .unwrap_or_default();
        let score = duration_score(duration_diff)
            + title_score(&query.title, &track_name)
            + artist_score(&query.artist, rec.artist_name.as_deref().unwrap_or(""));
        if score < 60.0 {
            continue;
        }
        if let Some(result) = record_to_result(&rec) {
            if best
                .as_ref()
                .is_none_or(|(best_score, _)| score > *best_score)
            {
                best = Some((score, result));
            }
        }
    }
    best.map(|(_, result)| result)
}

pub(crate) async fn lookup(
    client: &Client,
    base_url: &str,
    query: &LyricsQuery,
) -> Option<LyricsResult> {
    let base = base_url.trim_end_matches('/');
    if let Some(result) = exact_lookup(client, base, query).await {
        return Some(result);
    }
    search_lookup(client, base, query).await
}
