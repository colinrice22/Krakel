use std::str::FromStr;

use krakel_model::{AudioSource, PlayEvent};
use sqlx::Row;

use crate::error::Result;
use crate::records::{HistoryStats, TopArtist, TopTrack};
use crate::LibraryStore;

fn row_to_play_event(row: &sqlx::sqlite::SqliteRow) -> Result<PlayEvent> {
    let source: String = row.try_get("source")?;
    let duration_ms: i64 = row.try_get("duration_ms")?;
    let played_ms: i64 = row.try_get("played_ms")?;
    Ok(PlayEvent {
        track_ref: row.try_get("track_ref")?,
        source: AudioSource::from_str(&source).unwrap_or_default(),
        title: row.try_get("title")?,
        artist: row.try_get("artist")?,
        album: row.try_get("album")?,
        duration_ms: duration_ms.max(0) as u64,
        played_ms: played_ms.max(0) as u64,
        played_at: row.try_get("played_at")?,
    })
}

impl LibraryStore {
    /// Log a qualified play (>= 30s). Returns `false` when filtered out.
    pub async fn log_play(&self, event: &PlayEvent) -> Result<bool> {
        if !event.is_qualified() {
            return Ok(false);
        }
        let played_at = if event.played_at.is_empty() {
            crate::util::now_rfc3339()
        } else {
            event.played_at.clone()
        };
        sqlx::query(
            "INSERT INTO play_history (
                track_ref, source, title, artist, album, duration_ms, played_ms, played_at
            ) VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&event.track_ref)
        .bind(event.source.as_str())
        .bind(&event.title)
        .bind(&event.artist)
        .bind(&event.album)
        .bind(event.duration_ms as i64)
        .bind(event.played_ms as i64)
        .bind(played_at)
        .execute(&self.pool)
        .await?;
        Ok(true)
    }

    pub async fn recent_plays(&self, limit: u32) -> Result<Vec<PlayEvent>> {
        let rows = sqlx::query(
            "SELECT track_ref, source, title, artist, album, duration_ms, played_ms, played_at
             FROM play_history ORDER BY played_at DESC, id DESC LIMIT ?",
        )
        .bind(i64::from(limit))
        .fetch_all(&self.pool)
        .await?;
        rows.iter().map(row_to_play_event).collect()
    }

    pub async fn top_tracks(&self, limit: u32) -> Result<Vec<TopTrack>> {
        let rows = sqlx::query(
            "SELECT track_ref, MAX(title) AS title, MAX(artist) AS artist,
                    COUNT(*) AS plays, COALESCE(SUM(played_ms), 0) AS played_ms
             FROM play_history
             GROUP BY track_ref
             ORDER BY plays DESC, played_ms DESC, track_ref ASC
             LIMIT ?",
        )
        .bind(i64::from(limit))
        .fetch_all(&self.pool)
        .await?;
        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            let plays: i64 = row.try_get("plays")?;
            let played_ms: i64 = row.try_get("played_ms")?;
            out.push(TopTrack {
                track_ref: row.try_get("track_ref")?,
                title: row.try_get("title")?,
                artist: row.try_get("artist")?,
                plays: plays.max(0) as u64,
                played_ms: played_ms.max(0) as u64,
            });
        }
        Ok(out)
    }

    pub async fn top_artists(&self, limit: u32) -> Result<Vec<TopArtist>> {
        let rows = sqlx::query(
            "SELECT artist, COUNT(*) AS plays, COALESCE(SUM(played_ms), 0) AS played_ms
             FROM play_history
             GROUP BY artist
             ORDER BY plays DESC, played_ms DESC, artist ASC
             LIMIT ?",
        )
        .bind(i64::from(limit))
        .fetch_all(&self.pool)
        .await?;
        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            let plays: i64 = row.try_get("plays")?;
            let played_ms: i64 = row.try_get("played_ms")?;
            out.push(TopArtist {
                artist: row.try_get("artist")?,
                plays: plays.max(0) as u64,
                played_ms: played_ms.max(0) as u64,
            });
        }
        Ok(out)
    }

    pub async fn total_listening_ms(&self) -> Result<u64> {
        let total: i64 = sqlx::query_scalar("SELECT COALESCE(SUM(played_ms), 0) FROM play_history")
            .fetch_one(&self.pool)
            .await?;
        Ok(total.max(0) as u64)
    }

    pub async fn total_plays(&self) -> Result<u64> {
        let total: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM play_history")
            .fetch_one(&self.pool)
            .await?;
        Ok(total.max(0) as u64)
    }

    /// Combined history dashboard aggregation.
    pub async fn history_stats(&self, limit: u32) -> Result<HistoryStats> {
        Ok(HistoryStats {
            total_plays: self.total_plays().await?,
            total_listening_ms: self.total_listening_ms().await?,
            top_tracks: self.top_tracks(limit).await?,
            top_artists: self.top_artists(limit).await?,
        })
    }
}
