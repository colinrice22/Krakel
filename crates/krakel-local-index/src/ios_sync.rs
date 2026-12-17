use std::collections::HashMap;

use krakel_model::IosSyncStatus;
use sqlx::Row;

use crate::error::Result;
use crate::records::{IosSyncDiff, IosSyncRecord};
use crate::util::{flat_ios_filename, now_rfc3339};
use crate::LibraryStore;

fn row_to_sync_record(row: &sqlx::sqlite::SqliteRow) -> Result<IosSyncRecord> {
    let status_json: String = row.try_get("status")?;
    let status: IosSyncStatus =
        serde_json::from_str(&status_json).unwrap_or(IosSyncStatus::Pending);
    Ok(IosSyncRecord {
        device_udid: row.try_get("device_udid")?,
        local_rel_path: row.try_get("local_rel_path")?,
        flat_ios_filename: row.try_get("flat_ios_filename")?,
        content_sha256: row.try_get("content_sha256")?,
        synced_at: row.try_get("synced_at")?,
        status,
    })
}

impl LibraryStore {
    /// Insert or update sync state for one file on one device.
    pub async fn upsert_ios_sync_state(&self, record: &IosSyncRecord) -> Result<()> {
        let status_json = serde_json::to_string(&record.status)?;
        sqlx::query(
            "INSERT INTO ios_sync_state (
                device_udid, local_rel_path, flat_ios_filename,
                content_sha256, synced_at, status
            ) VALUES (?, ?, ?, ?, ?, ?)
            ON CONFLICT(device_udid, local_rel_path) DO UPDATE SET
                flat_ios_filename = excluded.flat_ios_filename,
                content_sha256 = excluded.content_sha256,
                synced_at = excluded.synced_at,
                status = excluded.status",
        )
        .bind(&record.device_udid)
        .bind(&record.local_rel_path)
        .bind(&record.flat_ios_filename)
        .bind(&record.content_sha256)
        .bind(&record.synced_at)
        .bind(status_json)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Record a successfully synced file for a device.
    pub async fn mark_ios_synced(
        &self,
        device_udid: &str,
        local_rel_path: &str,
        flat_ios_filename: &str,
        content_sha256: &str,
    ) -> Result<()> {
        self.upsert_ios_sync_state(&IosSyncRecord {
            device_udid: device_udid.to_string(),
            local_rel_path: local_rel_path.to_string(),
            flat_ios_filename: flat_ios_filename.to_string(),
            content_sha256: content_sha256.to_string(),
            synced_at: Some(now_rfc3339()),
            status: IosSyncStatus::Synced,
        })
        .await
    }

    /// Update status/synced_at for an existing device file record.
    pub async fn set_ios_sync_status(
        &self,
        device_udid: &str,
        local_rel_path: &str,
        status: &IosSyncStatus,
        synced_at: Option<&str>,
    ) -> Result<bool> {
        let status_json = serde_json::to_string(status)?;
        let result = sqlx::query(
            "UPDATE ios_sync_state SET status = ?, synced_at = ?
             WHERE device_udid = ? AND local_rel_path = ?",
        )
        .bind(status_json)
        .bind(synced_at)
        .bind(device_udid)
        .bind(local_rel_path)
        .execute(&self.pool)
        .await?;
        Ok(result.rows_affected() > 0)
    }

    pub async fn list_ios_sync_state(&self, device_udid: &str) -> Result<Vec<IosSyncRecord>> {
        let rows = sqlx::query(
            "SELECT device_udid, local_rel_path, flat_ios_filename,
                    content_sha256, synced_at, status
             FROM ios_sync_state WHERE device_udid = ?
             ORDER BY local_rel_path",
        )
        .bind(device_udid)
        .fetch_all(&self.pool)
        .await?;
        rows.iter().map(row_to_sync_record).collect()
    }

    /// Compute pending/synced/stale state for a device against the local library.
    pub async fn ios_sync_diff(&self, device_udid: &str) -> Result<IosSyncDiff> {
        let tracks = self.list_local_tracks().await?;
        let states = self.list_ios_sync_state(device_udid).await?;
        let mut state_map: HashMap<String, IosSyncRecord> = states
            .into_iter()
            .map(|record| (record.local_rel_path.clone(), record))
            .collect();

        let mut diff = IosSyncDiff::default();
        for track in tracks {
            let flat_name = flat_ios_filename(&track.rel_path);
            match state_map.remove(&track.rel_path) {
                Some(state)
                    if state.status.is_synced()
                        && state.content_sha256 == track.content_sha256
                        && state.flat_ios_filename == flat_name =>
                {
                    diff.synced.push(state);
                }
                Some(state) => {
                    let status = match state.status {
                        IosSyncStatus::Failed(reason) => IosSyncStatus::Failed(reason),
                        _ => IosSyncStatus::Pending,
                    };
                    diff.pending.push(IosSyncRecord {
                        device_udid: device_udid.to_string(),
                        local_rel_path: track.rel_path,
                        flat_ios_filename: flat_name,
                        content_sha256: track.content_sha256,
                        synced_at: state.synced_at,
                        status,
                    });
                }
                None => diff.pending.push(IosSyncRecord {
                    device_udid: device_udid.to_string(),
                    local_rel_path: track.rel_path,
                    flat_ios_filename: flat_name,
                    content_sha256: track.content_sha256,
                    synced_at: None,
                    status: IosSyncStatus::Pending,
                }),
            }
        }
        diff.stale = state_map.into_values().collect();
        diff.stale
            .sort_by(|a, b| a.local_rel_path.cmp(&b.local_rel_path));
        Ok(diff)
    }
}
