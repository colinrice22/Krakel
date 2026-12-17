use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use reqwest::{Client, Method};
use serde_json::Value;
use tokio::sync::{watch, Mutex};

use crate::cache::{now_secs, WebCache};
use crate::error::{is_invalid_grant, is_quota_exceeded, WebApiError};

pub use crate::error::WebApiError as ApiError;

pub const TTL_ME: u64 = 24 * 60 * 60;
pub const TTL_PLAYLISTS: u64 = 10 * 60;
pub const TTL_PLAYLIST_ITEMS: u64 = 30 * 60;
pub const TTL_LIKED: u64 = 5 * 60;
pub const TTL_SAVED: u64 = 30 * 60;
pub const TTL_SEARCH: u64 = 10 * 60;
pub const TTL_BATCH: u64 = 24 * 60 * 60;
pub const TTL_RECENT: u64 = 5 * 60;
const QUOTA_META_KEY: &str = "quota_cooldown_until";
const MAX_RETRIES: u32 = 2;
const DEFAULT_QUOTA_COOLDOWN_SECS: u64 = 5 * 60;

#[derive(Debug, Clone)]
enum RawError {
    Transport(String),
    Status {
        status: u16,
        path: String,
        body: String,
    },
    ReauthRequired,
    QuotaExceeded,
}

impl RawError {
    fn into_api(self) -> WebApiError {
        match self {
            Self::Transport(message) => WebApiError::Transport(message),
            Self::Status { status, path, body } => WebApiError::Status { status, path, body },
            Self::ReauthRequired => WebApiError::ReauthRequired,
            Self::QuotaExceeded => WebApiError::QuotaExceeded,
        }
    }
}

type InflightMap = HashMap<String, watch::Receiver<Option<Result<String, RawError>>>>;

fn truncate(body: &str, max_chars: usize) -> String {
    body.chars().take(max_chars).collect()
}

pub(crate) fn collect_strings<I, S>(iter: I) -> Vec<String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    iter.into_iter()
        .map(|value| value.as_ref().to_string())
        .collect()
}

fn now_u64() -> u64 {
    now_secs().max(0) as u64
}

fn parse_retry_after(headers: &reqwest::header::HeaderMap) -> Option<u64> {
    headers
        .get("retry-after")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.trim().parse::<u64>().ok())
}

/// Normalize a playlist URI or raw ID into a raw ID.
pub fn playlist_id(value: &str) -> &str {
    value
        .strip_prefix("spotify:playlist:")
        .unwrap_or(value)
        .trim()
}

pub fn playlist_items_path(value: &str) -> String {
    format!("/playlists/{}/items", playlist_id(value))
}

pub fn search_params(query: &str, limit: u8) -> Vec<(&'static str, String)> {
    vec![
        ("q", query.to_string()),
        ("type", "track,album,artist,playlist".to_string()),
        ("best_match", "true".to_string()),
        ("limit", limit.clamp(1, 10).to_string()),
    ]
}

#[derive(Debug, Clone)]
pub struct SpotifyClient {
    http: Client,
    base_url: String,
    access_token: String,
    pub(crate) cache: Option<Arc<WebCache>>,
    breaker_until: Arc<AtomicU64>,
    quota_cooldown_secs: u64,
    retry_backoff_ms: u64,
    inflight: Arc<Mutex<InflightMap>>,
}

impl SpotifyClient {
    pub fn new(access_token: impl Into<String>) -> Self {
        Self {
            http: Client::builder()
                .timeout(Duration::from_secs(20))
                .build()
                .unwrap_or_else(|_| Client::new()),
            base_url: "https://api.spotify.com/v1".to_string(),
            access_token: access_token.into(),
            cache: None,
            breaker_until: Arc::new(AtomicU64::new(0)),
            quota_cooldown_secs: DEFAULT_QUOTA_COOLDOWN_SECS,
            retry_backoff_ms: 50,
            inflight: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn with_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = base_url.into().trim_end_matches('/').to_string();
        self
    }

    pub fn with_http(mut self, http: Client) -> Self {
        self.http = http;
        self
    }

    pub fn with_cache(mut self, cache: Arc<WebCache>) -> Self {
        self.cache = Some(cache);
        self
    }

    pub fn with_retry_backoff_ms(mut self, ms: u64) -> Self {
        self.retry_backoff_ms = ms;
        self
    }

    pub fn with_quota_cooldown_secs(mut self, secs: u64) -> Self {
        self.quota_cooldown_secs = secs;
        self
    }

    pub fn set_access_token(&mut self, access_token: impl Into<String>) {
        self.access_token = access_token.into();
    }

    pub async fn quota_breaker_active(&self) -> bool {
        self.quota_until().await > now_u64()
    }

    async fn quota_until(&self) -> u64 {
        let in_memory = self.breaker_until.load(Ordering::SeqCst);
        if in_memory > now_u64() {
            return in_memory;
        }
        if let Some(cache) = &self.cache {
            if let Ok(Some(value)) = cache.meta_get(QUOTA_META_KEY).await {
                if let Ok(until) = value.parse::<u64>() {
                    if until > now_u64() {
                        self.breaker_until.store(until, Ordering::SeqCst);
                        return until;
                    }
                }
            }
        }
        0
    }

    async fn trip_quota_breaker(&self, retry_after: Option<u64>) {
        let seconds = retry_after
            .filter(|secs| *secs > 0)
            .unwrap_or(self.quota_cooldown_secs)
            .min(self.quota_cooldown_secs.max(1));
        let until = now_u64().saturating_add(seconds);
        self.breaker_until.store(until, Ordering::SeqCst);
        if let Some(cache) = &self.cache {
            let _ = cache.meta_set(QUOTA_META_KEY, &until.to_string()).await;
        }
    }

    async fn execute_request(
        &self,
        method: &Method,
        path: &str,
        query: &[(&str, String)],
        body: Option<&Value>,
    ) -> Result<String, RawError> {
        let url = format!("{}{}", self.base_url, path);
        let mut transient_attempts = 0u32;
        let mut rate_attempts = 0u32;
        loop {
            let mut request = self
                .http
                .request(method.clone(), &url)
                .bearer_auth(&self.access_token)
                .header("Accept", "application/json");
            if !query.is_empty() {
                request = request.query(query);
            }
            if let Some(body) = body {
                request = request.json(body);
            }
            let response = request
                .send()
                .await
                .map_err(|err| RawError::Transport(err.to_string()))?;
            let status = response.status().as_u16();
            let retry_after = parse_retry_after(response.headers());
            let text = response
                .text()
                .await
                .map_err(|err| RawError::Transport(err.to_string()))?;
            if status == 400 && is_invalid_grant(&text) {
                return Err(RawError::ReauthRequired);
            }
            if (status == 429 || status == 403) && is_quota_exceeded(&text) {
                self.trip_quota_breaker(retry_after).await;
                return Err(RawError::QuotaExceeded);
            }
            if status == 429 && rate_attempts < MAX_RETRIES {
                rate_attempts += 1;
                let wait = retry_after.unwrap_or(1).min(60);
                if wait > 0 {
                    tokio::time::sleep(Duration::from_secs(wait)).await;
                }
                continue;
            }
            if matches!(status, 502..=504) && transient_attempts < MAX_RETRIES {
                transient_attempts += 1;
                let backoff = self
                    .retry_backoff_ms
                    .saturating_mul(transient_attempts as u64);
                if backoff > 0 {
                    tokio::time::sleep(Duration::from_millis(backoff)).await;
                }
                continue;
            }
            if (200..300).contains(&status) {
                return Ok(text);
            }
            return Err(RawError::Status {
                status,
                path: path.to_string(),
                body: truncate(&text, 400),
            });
        }
    }

    pub(crate) async fn get_raw(
        &self,
        path: &str,
        query: &[(&str, String)],
    ) -> Result<String, WebApiError> {
        if self.quota_breaker_active().await {
            return Err(WebApiError::QuotaExceeded);
        }
        let key = format!("{path}?{query:?}");
        let (is_leader, sender, receiver) = {
            let mut map = self.inflight.lock().await;
            if let Some(rx) = map.get(&key) {
                (false, None, Some(rx.clone()))
            } else {
                let (tx, rx) = watch::channel(None);
                map.insert(key.clone(), rx.clone());
                (true, Some(tx), None)
            }
        };
        if !is_leader {
            let mut rx = receiver.expect("follower receiver");
            loop {
                let current = rx.borrow().clone();
                if let Some(result) = current {
                    return result.map_err(RawError::into_api);
                }
                if rx.changed().await.is_err() {
                    return Err(WebApiError::Transport(
                        "coalesced request cancelled".to_string(),
                    ));
                }
            }
        }
        let result = self.execute_request(&Method::GET, path, query, None).await;
        if let Some(tx) = sender {
            let _ = tx.send(Some(result.clone()));
        }
        self.inflight.lock().await.remove(&key);
        result.map_err(RawError::into_api)
    }

    pub(crate) async fn execute_json(
        &self,
        method: Method,
        path: &str,
        query: &[(&str, String)],
        body: Option<&Value>,
    ) -> Result<String, WebApiError> {
        self.execute_request(&method, path, query, body)
            .await
            .map_err(RawError::into_api)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn playlist_path_accepts_id_or_uri() {
        assert_eq!(playlist_items_path("abc123"), "/playlists/abc123/items");
        assert_eq!(
            playlist_items_path("spotify:playlist:abc123"),
            "/playlists/abc123/items"
        );
    }

    #[test]
    fn search_params_set_best_match_and_clamp_limit() {
        let params = search_params("jace wockhardt", 99);
        let map: std::collections::HashMap<_, _> = params.into_iter().collect();
        assert_eq!(map.get("best_match").map(String::as_str), Some("true"));
        assert_eq!(map.get("limit").map(String::as_str), Some("10"));
        assert_eq!(
            map.get("type").map(String::as_str),
            Some("track,album,artist,playlist")
        );
        assert_eq!(map.get("q").map(String::as_str), Some("jace wockhardt"));
    }
}
