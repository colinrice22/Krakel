use std::path::Path;
use std::str::FromStr;
use std::time::Duration;

use sqlx::sqlite::{SqliteConnectOptions, SqlitePool, SqlitePoolOptions};

use crate::error::Result;
use crate::util::now_rfc3339;

/// Append-only migration list. Never edit an entry once shipped; append new ones.
const MIGRATIONS: &[(&str, &str)] = &[
    (
        "0001_local_tracks",
        include_str!("../migrations/0001_local_tracks.sql"),
    ),
    (
        "0002_mixtapes",
        include_str!("../migrations/0002_mixtapes.sql"),
    ),
    (
        "0003_track_clips",
        include_str!("../migrations/0003_track_clips.sql"),
    ),
    (
        "0004_play_history",
        include_str!("../migrations/0004_play_history.sql"),
    ),
    (
        "0005_ios_sync_state",
        include_str!("../migrations/0005_ios_sync_state.sql"),
    ),
];

/// Unified SQLite-backed local index for library, mixtapes, clips, history, and iOS sync.
#[derive(Debug, Clone)]
pub struct LibraryStore {
    pub(crate) pool: SqlitePool,
}

impl LibraryStore {
    /// Open (or create) a SQLite database file and apply pending migrations.
    pub async fn open(path: impl AsRef<Path>) -> Result<Self> {
        let options = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true)
            .foreign_keys(true)
            .busy_timeout(Duration::from_secs(5));
        let pool = SqlitePoolOptions::new()
            .max_connections(5)
            .connect_with(options)
            .await?;
        Self::from_pool(pool).await
    }

    /// Open an in-memory database (single connection so schema is shared).
    pub async fn open_in_memory() -> Result<Self> {
        let options = SqliteConnectOptions::from_str("sqlite::memory:")?.foreign_keys(true);
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(options)
            .await?;
        Self::from_pool(pool).await
    }

    /// Wrap an existing pool and run pending migrations.
    pub async fn from_pool(pool: SqlitePool) -> Result<Self> {
        run_migrations(&pool).await?;
        Ok(Self { pool })
    }

    pub fn pool(&self) -> &SqlitePool {
        &self.pool
    }
}

async fn run_migrations(pool: &SqlitePool) -> Result<()> {
    sqlx::query(
        "CREATE TABLE IF NOT EXISTS krakel_migrations (
            version TEXT PRIMARY KEY,
            applied_at TEXT NOT NULL
        )",
    )
    .execute(pool)
    .await?;

    for (version, sql) in MIGRATIONS {
        let applied: Option<String> =
            sqlx::query_scalar("SELECT version FROM krakel_migrations WHERE version = ?")
                .bind(version)
                .fetch_optional(pool)
                .await?;
        if applied.is_some() {
            continue;
        }
        sqlx::raw_sql(sql).execute(pool).await?;
        sqlx::query("INSERT INTO krakel_migrations (version, applied_at) VALUES (?, ?)")
            .bind(version)
            .bind(now_rfc3339())
            .execute(pool)
            .await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn migrations_are_idempotent_and_applied_once() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("index.sqlite");
        let store = LibraryStore::open(&path).await.unwrap();
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM krakel_migrations")
            .fetch_one(store.pool())
            .await
            .unwrap();
        assert_eq!(count, 5);
        drop(store);

        let reopened = LibraryStore::open(&path).await.unwrap();
        let count_after: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM krakel_migrations")
            .fetch_one(reopened.pool())
            .await
            .unwrap();
        assert_eq!(count_after, 5);
    }
}
