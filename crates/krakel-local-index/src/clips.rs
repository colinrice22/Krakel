use krakel_model::TrackClip;
use sqlx::Row;

use crate::error::Result;
use crate::util::now_rfc3339;
use crate::LibraryStore;

fn row_to_clip(row: &sqlx::sqlite::SqliteRow) -> Result<TrackClip> {
    let position_ms: i64 = row.try_get("position_ms")?;
    Ok(TrackClip {
        id: row.try_get("id")?,
        track_ref: row.try_get("track_ref")?,
        position_ms: position_ms.max(0) as u64,
        note: row.try_get("note")?,
        created_at: row.try_get("created_at")?,
    })
}

impl LibraryStore {
    /// Insert a new clip bookmark; timestamps default to now when empty.
    pub async fn create_clip(&self, clip: &TrackClip) -> Result<()> {
        let created_at = if clip.created_at.is_empty() {
            now_rfc3339()
        } else {
            clip.created_at.clone()
        };
        sqlx::query(
            "INSERT INTO track_clips (id, track_ref, position_ms, note, created_at)
             VALUES (?, ?, ?, ?, ?)",
        )
        .bind(&clip.id)
        .bind(&clip.track_ref)
        .bind(clip.position_ms as i64)
        .bind(&clip.note)
        .bind(&created_at)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn get_clip(&self, id: &str) -> Result<Option<TrackClip>> {
        let row = sqlx::query(
            "SELECT id, track_ref, position_ms, note, created_at
             FROM track_clips WHERE id = ?",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        row.as_ref().map(row_to_clip).transpose()
    }

    pub async fn list_clips_for_track(&self, track_ref: &str) -> Result<Vec<TrackClip>> {
        let rows = sqlx::query(
            "SELECT id, track_ref, position_ms, note, created_at
             FROM track_clips WHERE track_ref = ?
             ORDER BY position_ms ASC, created_at ASC, id ASC",
        )
        .bind(track_ref)
        .fetch_all(&self.pool)
        .await?;
        rows.iter().map(row_to_clip).collect()
    }

    pub async fn list_clips(&self) -> Result<Vec<TrackClip>> {
        let rows = sqlx::query(
            "SELECT id, track_ref, position_ms, note, created_at
             FROM track_clips ORDER BY created_at DESC, id ASC",
        )
        .fetch_all(&self.pool)
        .await?;
        rows.iter().map(row_to_clip).collect()
    }

    pub async fn update_clip(&self, clip: &TrackClip) -> Result<bool> {
        let result = sqlx::query(
            "UPDATE track_clips SET track_ref = ?, position_ms = ?, note = ? WHERE id = ?",
        )
        .bind(&clip.track_ref)
        .bind(clip.position_ms as i64)
        .bind(&clip.note)
        .bind(&clip.id)
        .execute(&self.pool)
        .await?;
        Ok(result.rows_affected() > 0)
    }

    pub async fn delete_clip(&self, id: &str) -> Result<bool> {
        let result = sqlx::query("DELETE FROM track_clips WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(result.rows_affected() > 0)
    }
}
