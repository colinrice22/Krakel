//! SQLite lyrics cache (runtime-checked sqlx queries only).
//!
//! Negative results expire after 6 hours so misses do not hammer providers;
//! found results live for 30 days.

use std::path::Path;

use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::SqlitePool;

use crate::LyricsResult;

pub const MISS_TTL_MS: i64 = 6 * 60 * 60 * 1_000;
pub const HIT_TTL_MS: i64 = 30 * 24 * 60 * 60 * 1_000;

#[derive(Debug, thiserror::Error)]
pub enum CacheError {
    #[error("sqlite error: {0}")]
    Sqlx(#[from] sqlx::Error),
    #[error("cache json error: {0}")]
    Json(#[from] serde_json::Error),
}

#[derive(Debug, Clone)]
pub struct LyricsCache {
    pool: SqlitePool,
}

impl LyricsCache {
    pub async fn open(path: impl AsRef<Path>) -> Result<Self, CacheError> {
        let options = SqliteConnectOptions::new()
            .filename(path.as_ref())
            .create_if_missing(true);
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(options)
            .await?;
        Self::from_pool(pool).await
    }

    pub async fn in_memory() -> Result<Self, CacheError> {
        let options = SqliteConnectOptions::new().in_memory(true);
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(options)
            .await?;
        Self::from_pool(pool).await
    }

    async fn from_pool(pool: SqlitePool) -> Result<Self, CacheError> {
        sqlx::query(
            "CREATE TABLE IF NOT EXISTS lyrics_cache (\
                cache_key TEXT PRIMARY KEY NOT NULL, \
                result_json TEXT NOT NULL, \
                found INTEGER NOT NULL, \
                fetched_at INTEGER NOT NULL)",
        )
        .execute(&pool)
        .await?;
        Ok(Self { pool })
    }

    pub async fn get(&self, key: &str, now_ms: i64) -> Result<Option<LyricsResult>, CacheError> {
        let row: Option<(String, i64, i64)> = sqlx::query_as(
            "SELECT result_json, found, fetched_at FROM lyrics_cache WHERE cache_key = ?",
        )
        .bind(key)
        .fetch_optional(&self.pool)
        .await?;
        let Some((json, found, fetched_at)) = row else {
            return Ok(None);
        };
        let age = now_ms.saturating_sub(fetched_at);
        let ttl = if found != 0 { HIT_TTL_MS } else { MISS_TTL_MS };
        if age >= ttl {
            return Ok(None);
        }
        Ok(serde_json::from_str(&json).ok())
    }

    pub async fn put(
        &self,
        key: &str,
        result: &LyricsResult,
        now_ms: i64,
    ) -> Result<(), CacheError> {
        let json = serde_json::to_string(result)?;
        let found = i64::from(result.found);
        sqlx::query(
            "INSERT INTO lyrics_cache (cache_key, result_json, found, fetched_at) \
             VALUES (?, ?, ?, ?) \
             ON CONFLICT(cache_key) DO UPDATE SET \
                result_json = excluded.result_json, \
                found = excluded.found, \
                fetched_at = excluded.fetched_at",
        )
        .bind(key)
        .bind(json)
        .bind(found)
        .bind(now_ms)
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::LyricLine;

    fn sample_result() -> LyricsResult {
        LyricsResult {
            found: true,
            source: Some("lrclib".into()),
            synced: true,
            instrumental: false,
            lines: vec![LyricLine {
                t: Some(1_000),
                text: "hello".into(),
                words: Vec::new(),
            }],
        }
    }

    #[tokio::test]
    async fn hit_and_miss_roundtrip() {
        let cache = LyricsCache::in_memory().await.unwrap();
        let result = sample_result();
        cache.put("a|b|1", &result, 1_000).await.unwrap();
        assert_eq!(cache.get("a|b|1", 1_000).await.unwrap(), Some(result));
        assert_eq!(cache.get("missing", 1_000).await.unwrap(), None);
    }

    #[tokio::test]
    async fn hit_ttl_is_thirty_days() {
        let cache = LyricsCache::in_memory().await.unwrap();
        let result = sample_result();
        cache.put("hit", &result, 0).await.unwrap();
        assert!(cache.get("hit", HIT_TTL_MS - 1).await.unwrap().is_some());
        assert!(cache.get("hit", HIT_TTL_MS).await.unwrap().is_none());
    }

    #[tokio::test]
    async fn negative_ttl_is_six_hours() {
        let cache = LyricsCache::in_memory().await.unwrap();
        let miss = LyricsResult::not_found();
        cache.put("miss", &miss, 10_000).await.unwrap();
        assert!(cache
            .get("miss", 10_000 + MISS_TTL_MS - 1)
            .await
            .unwrap()
            .is_some());
        assert!(cache
            .get("miss", 10_000 + MISS_TTL_MS)
            .await
            .unwrap()
            .is_none());
    }

    #[tokio::test]
    async fn put_overwrites_existing_entry() {
        let cache = LyricsCache::in_memory().await.unwrap();
        cache.put("k", &LyricsResult::not_found(), 0).await.unwrap();
        let result = sample_result();
        cache.put("k", &result, 5).await.unwrap();
        assert_eq!(cache.get("k", 5).await.unwrap(), Some(result));
    }
}
