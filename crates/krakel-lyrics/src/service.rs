//! Lyrics service: LRCLIB -> NetEase provider chain with SQLite caching.

use reqwest::Client;

use crate::cache::LyricsCache;
use crate::http::default_client;
use crate::scoring::cache_key;
use crate::{lrclib, netease, LyricsResult};

const DEFAULT_LRCLIB_BASE: &str = "https://lrclib.net";
const DEFAULT_NETEASE_BASE: &str = "https://music.163.com";

/// Lookup query for the current track.
#[derive(Debug, Clone, Default)]
pub struct LyricsQuery {
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub duration_ms: u64,
}

impl LyricsQuery {
    pub fn new(title: impl Into<String>, artist: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            artist: artist.into(),
            album: None,
            duration_ms: 0,
        }
    }

    pub fn with_album(mut self, album: impl Into<String>) -> Self {
        self.album = Some(album.into());
        self
    }

    pub fn with_duration_ms(mut self, duration_ms: u64) -> Self {
        self.duration_ms = duration_ms;
        self
    }
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

/// LRCLIB-first lyrics resolver with optional SQLite cache.
#[derive(Clone)]
pub struct LyricsService {
    http: Client,
    lrclib_base_url: String,
    netease_base_url: String,
    cache: Option<LyricsCache>,
}

impl Default for LyricsService {
    fn default() -> Self {
        Self::new()
    }
}

impl LyricsService {
    pub fn new() -> Self {
        Self {
            http: default_client(),
            lrclib_base_url: DEFAULT_LRCLIB_BASE.to_string(),
            netease_base_url: DEFAULT_NETEASE_BASE.to_string(),
            cache: None,
        }
    }

    pub fn with_cache(mut self, cache: LyricsCache) -> Self {
        self.cache = Some(cache);
        self
    }

    pub fn with_lrclib_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.lrclib_base_url = base_url.into();
        self
    }

    pub fn with_netease_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.netease_base_url = base_url.into();
        self
    }

    pub fn with_http(mut self, http: Client) -> Self {
        self.http = http;
        self
    }

    pub async fn get(&self, query: &LyricsQuery) -> LyricsResult {
        let title = query.title.trim();
        if title.is_empty() {
            return LyricsResult::not_found();
        }
        let key = cache_key(&query.artist, title, query.duration_ms);
        let now = now_ms();
        if let Some(cache) = &self.cache {
            if let Ok(Some(hit)) = cache.get(&key, now).await {
                return hit;
            }
        }

        let mut result = lrclib::lookup(&self.http, &self.lrclib_base_url, query).await;
        if result.is_none() {
            result = netease::lookup(&self.http, &self.netease_base_url, query).await;
        }
        let result = result.unwrap_or_else(LyricsResult::not_found);
        if let Some(cache) = &self.cache {
            let _ = cache.put(&key, &result, now).await;
        }
        result
    }
}
