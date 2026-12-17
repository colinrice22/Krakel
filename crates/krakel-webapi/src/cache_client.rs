use reqwest::Method;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::cache::{now_secs, CacheEntry};
use crate::client::SpotifyClient;
use crate::error::WebApiError;

fn extract_snapshot_id(text: &str) -> Option<String> {
    let value: Value = serde_json::from_str(text).ok()?;
    value
        .get("snapshot_id")
        .and_then(Value::as_str)
        .map(str::to_string)
}

impl SpotifyClient {
    pub(crate) async fn send_json(
        &self,
        method: Method,
        path: &str,
        query: &[(&str, String)],
        body: Option<&Value>,
    ) -> Result<String, WebApiError> {
        if self.quota_breaker_active().await {
            return Err(WebApiError::QuotaExceeded);
        }
        self.execute_json(method, path, query, body).await
    }

    pub(crate) fn decode<T: DeserializeOwned>(text: &str, path: &str) -> Result<T, WebApiError> {
        serde_json::from_str(text).map_err(|source| WebApiError::Decode {
            path: path.to_string(),
            source,
        })
    }

    pub(crate) async fn get_typed<T: DeserializeOwned>(
        &self,
        path: &str,
        query: &[(&str, String)],
    ) -> Result<T, WebApiError> {
        let text = self.get_raw(path, query).await?;
        Self::decode(&text, path)
    }

    async fn cached_entry(&self, key: &str) -> Option<CacheEntry> {
        match &self.cache {
            Some(cache) => cache.get(key).await.ok().flatten(),
            None => None,
        }
    }

    async fn store_cache(&self, key: &str, text: &str, ttl_secs: u64, snapshot_id: Option<&str>) {
        if let Some(cache) = &self.cache {
            let _ = cache.put(key, text, ttl_secs, snapshot_id).await;
        }
    }

    /// GET with SQLite read-through cache and stale-on-quota fallback.
    pub(crate) async fn cached_json<T: DeserializeOwned>(
        &self,
        key: &str,
        path: &str,
        query: &[(&str, String)],
        ttl_secs: u64,
    ) -> Result<T, WebApiError> {
        let cached = self.cached_entry(key).await;
        if let Some(entry) = &cached {
            if entry.is_fresh(now_secs()) {
                return Self::decode(&entry.payload, path);
            }
        }
        if self.quota_breaker_active().await {
            return match cached {
                Some(entry) => Self::decode(&entry.payload, path),
                None => Err(WebApiError::QuotaExceeded),
            };
        }
        match self.get_raw(path, query).await {
            Ok(text) => {
                let parsed: T = Self::decode(&text, path)?;
                let snapshot = extract_snapshot_id(&text);
                self.store_cache(key, &text, ttl_secs, snapshot.as_deref())
                    .await;
                Ok(parsed)
            }
            Err(WebApiError::QuotaExceeded) => match cached {
                Some(entry) => Self::decode(&entry.payload, path),
                None => Err(WebApiError::QuotaExceeded),
            },
            Err(err) => Err(err),
        }
    }
}
