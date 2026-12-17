use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::{Row, SqlitePool};

pub fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs() as i64)
        .unwrap_or(0)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CacheEntry {
    pub payload: String,
    pub expires_at: i64,
    pub updated_at: i64,
    pub snapshot_id: Option<String>,
}

impl CacheEntry {
    pub fn is_fresh(&self, now: i64) -> bool {
        self.expires_at > now
    }
}

#[derive(Debug, Clone)]
pub struct WebCache {
    pool: SqlitePool,
}

impl WebCache {
    pub async fn open(path: impl AsRef<Path>) -> Result<Self, String> {
        if let Some(parent) = path.as_ref().parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent).map_err(|err| err.to_string())?;
            }
        }
        let options = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true);
        let pool = SqlitePoolOptions::new()
            .max_connections(4)
            .connect_with(options)
            .await
            .map_err(|err| err.to_string())?;
        Self::from_pool(pool).await
    }

    pub async fn in_memory() -> Result<Self, String> {
        let options = SqliteConnectOptions::new().in_memory(true);
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(options)
            .await
            .map_err(|err| err.to_string())?;
        Self::from_pool(pool).await
    }

    pub async fn from_pool(pool: SqlitePool) -> Result<Self, String> {
        let cache = Self { pool };
        cache.init().await?;
        Ok(cache)
    }

    async fn init(&self) -> Result<(), String> {
        sqlx::query(
            "CREATE TABLE IF NOT EXISTS web_cache (\n\
             key TEXT PRIMARY KEY,\n\
             payload TEXT NOT NULL,\n\
             expires_at INTEGER NOT NULL,\n\
             updated_at INTEGER NOT NULL,\n\
             snapshot_id TEXT\n\
             )",
        )
        .execute(&self.pool)
        .await
        .map_err(|err| err.to_string())?;
        sqlx::query(
            "CREATE TABLE IF NOT EXISTS web_meta (\n\
             key TEXT PRIMARY KEY,\n\
             value TEXT NOT NULL\n\
             )",
        )
        .execute(&self.pool)
        .await
        .map_err(|err| err.to_string())?;
        Ok(())
    }

    pub async fn get(&self, key: &str) -> Result<Option<CacheEntry>, String> {
        let row = sqlx::query(
            "SELECT payload, expires_at, updated_at, snapshot_id FROM web_cache WHERE key = ?",
        )
        .bind(key)
        .fetch_optional(&self.pool)
        .await
        .map_err(|err| err.to_string())?;
        let Some(row) = row else {
            return Ok(None);
        };
        Ok(Some(CacheEntry {
            payload: row.try_get("payload").map_err(|e| e.to_string())?,
            expires_at: row.try_get("expires_at").map_err(|e| e.to_string())?,
            updated_at: row.try_get("updated_at").map_err(|e| e.to_string())?,
            snapshot_id: row.try_get("snapshot_id").map_err(|e| e.to_string())?,
        }))
    }

    pub async fn put(
        &self,
        key: &str,
        payload: &str,
        ttl_secs: u64,
        snapshot_id: Option<&str>,
    ) -> Result<(), String> {
        let now = now_secs();
        let expires_at = now.saturating_add(ttl_secs as i64);
        sqlx::query(
            "INSERT INTO web_cache (key, payload, expires_at, updated_at, snapshot_id)\n\
             VALUES (?, ?, ?, ?, ?)\n\
             ON CONFLICT(key) DO UPDATE SET\n\
             payload = excluded.payload,\n\
             expires_at = excluded.expires_at,\n\
             updated_at = excluded.updated_at,\n\
             snapshot_id = COALESCE(excluded.snapshot_id, web_cache.snapshot_id)",
        )
        .bind(key)
        .bind(payload)
        .bind(expires_at)
        .bind(now)
        .bind(snapshot_id)
        .execute(&self.pool)
        .await
        .map_err(|err| err.to_string())?;
        Ok(())
    }

    pub async fn invalidate(&self, key: &str) -> Result<(), String> {
        sqlx::query("DELETE FROM web_cache WHERE key = ?")
            .bind(key)
            .execute(&self.pool)
            .await
            .map_err(|err| err.to_string())?;
        Ok(())
    }

    pub async fn invalidate_prefix(&self, prefix: &str) -> Result<(), String> {
        sqlx::query("DELETE FROM web_cache WHERE key LIKE ?")
            .bind(format!("{prefix}%"))
            .execute(&self.pool)
            .await
            .map_err(|err| err.to_string())?;
        Ok(())
    }

    pub async fn expire(&self, key: &str) -> Result<(), String> {
        sqlx::query("UPDATE web_cache SET expires_at = 0 WHERE key = ?")
            .bind(key)
            .execute(&self.pool)
            .await
            .map_err(|err| err.to_string())?;
        Ok(())
    }

    pub async fn meta_get(&self, key: &str) -> Result<Option<String>, String> {
        let row = sqlx::query("SELECT value FROM web_meta WHERE key = ?")
            .bind(key)
            .fetch_optional(&self.pool)
            .await
            .map_err(|err| err.to_string())?;
        match row {
            Some(row) => Ok(Some(row.try_get("value").map_err(|e| e.to_string())?)),
            None => Ok(None),
        }
    }

    pub async fn meta_set(&self, key: &str, value: &str) -> Result<(), String> {
        sqlx::query(
            "INSERT INTO web_meta (key, value) VALUES (?, ?)\n\
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        )
        .bind(key)
        .bind(value)
        .execute(&self.pool)
        .await
        .map_err(|err| err.to_string())?;
        Ok(())
    }

    /// Apply a local optimistic liked-songs delta to every cached liked page.
    pub async fn update_liked_delta(
        &self,
        added: &[String],
        removed: &[String],
        ttl_secs: u64,
    ) -> Result<(), String> {
        let rows = sqlx::query("SELECT key, payload FROM web_cache WHERE key LIKE 'liked_songs:%'")
            .fetch_all(&self.pool)
            .await
            .map_err(|err| err.to_string())?;
        let now = now_secs();
        let expires_at = now.saturating_add(ttl_secs as i64);
        for row in rows {
            let key: String = row.try_get("key").map_err(|e| e.to_string())?;
            let payload: String = row.try_get("payload").map_err(|e| e.to_string())?;
            let Ok(mut value) = serde_json::from_str::<Value>(&payload) else {
                continue;
            };
            let Some(items) = value.get_mut("items").and_then(Value::as_array_mut) else {
                continue;
            };
            items.retain(|entry| {
                item_uri(entry)
                    .map(|uri| !removed.iter().any(|gone| gone == &uri))
                    .unwrap_or(true)
            });
            for uri in added {
                if !items
                    .iter()
                    .any(|entry| item_uri(entry).as_deref() == Some(uri.as_str()))
                {
                    items.insert(0, json!({ "added_at": null, "uri": uri }));
                }
            }
            let item_count = items.len() as u64;
            if let Some(total) = value.get_mut("total") {
                if total.is_number() {
                    *total = Value::from(item_count);
                }
            }
            let updated = value.to_string();
            sqlx::query(
                "UPDATE web_cache SET payload = ?, expires_at = ?, updated_at = ? WHERE key = ?",
            )
            .bind(updated)
            .bind(expires_at)
            .bind(now)
            .bind(key)
            .execute(&self.pool)
            .await
            .map_err(|err| err.to_string())?;
        }
        Ok(())
    }
}

fn item_uri(entry: &Value) -> Option<String> {
    if let Some(uri) = entry.get("uri").and_then(Value::as_str) {
        return Some(uri.to_string());
    }
    let track = entry.get("track").or_else(|| entry.get("item"))?;
    if let Some(uri) = track.get("uri").and_then(Value::as_str) {
        return Some(uri.to_string());
    }
    track
        .get("id")
        .and_then(Value::as_str)
        .map(|id| format!("spotify:track:{id}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn cache_roundtrip_and_delta() {
        let cache = WebCache::in_memory().await.unwrap();
        let payload = r#"{"items":[{"track":{"id":"a","name":"A"}},{"item":{"id":"b","name":"B"}}],"total":2}"#;
        cache
            .put("liked_songs:50:0", payload, 300, None)
            .await
            .unwrap();
        let entry = cache.get("liked_songs:50:0").await.unwrap().unwrap();
        assert!(entry.is_fresh(now_secs()));
        cache
            .update_liked_delta(
                &["spotify:track:c".to_string()],
                &["spotify:track:a".to_string()],
                300,
            )
            .await
            .unwrap();
        let updated = cache.get("liked_songs:50:0").await.unwrap().unwrap();
        let value: Value = serde_json::from_str(&updated.payload).unwrap();
        let uris: Vec<String> = value["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(item_uri)
            .collect();
        assert_eq!(uris, vec!["spotify:track:c", "spotify:track:b"]);
    }

    #[tokio::test]
    async fn meta_and_expire_work() {
        let cache = WebCache::in_memory().await.unwrap();
        cache.meta_set("quota", "123").await.unwrap();
        assert_eq!(
            cache.meta_get("quota").await.unwrap().as_deref(),
            Some("123")
        );
        cache.put("me", "{}", 3600, None).await.unwrap();
        cache.expire("me").await.unwrap();
        assert!(!cache.get("me").await.unwrap().unwrap().is_fresh(now_secs()));
    }
}
