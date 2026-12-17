use sqlx::sqlite::SqliteRow;
use sqlx::Row;

use crate::error::Result;
use crate::matcher::{normalize_artist, normalize_title};
use crate::util::now_rfc3339;
use crate::LibraryStore;
use crate::LocalTrack;

pub(crate) const TRACK_COLUMNS: &str = "id, rel_path, title, artists_json, album, \
    album_artist, track_no, disc_no, year, duration_ms, has_artwork, content_sha256, \
    mtime, remote_track_id, remote_audio_url, indexed_at";

pub(crate) fn row_to_local_track(row: &SqliteRow) -> Result<LocalTrack> {
    let artists_json: String = row.try_get("artists_json")?;
    let artists: Vec<String> = serde_json::from_str(&artists_json).unwrap_or_default();
    let track_no: Option<i64> = row.try_get("track_no")?;
    let disc_no: Option<i64> = row.try_get("disc_no")?;
    let year: Option<i64> = row.try_get("year")?;
    let duration_ms: i64 = row.try_get("duration_ms")?;
    let has_artwork: i64 = row.try_get("has_artwork")?;
    let mtime: i64 = row.try_get("mtime")?;
    Ok(LocalTrack {
        id: row.try_get("id")?,
        rel_path: row.try_get("rel_path")?,
        title: row.try_get("title")?,
        artists,
        album: row.try_get("album")?,
        album_artist: row.try_get("album_artist")?,
        track_no: track_no.map(|v| v as u32),
        disc_no: disc_no.map(|v| v as u32),
        year: year.map(|v| v as u32),
        duration_ms: duration_ms.max(0) as u64,
        has_artwork: has_artwork != 0,
        content_sha256: row.try_get("content_sha256")?,
        mtime: mtime.max(0) as u64,
        remote_track_id: row.try_get("remote_track_id")?,
        remote_audio_url: row.try_get("remote_audio_url")?,
        indexed_at: row.try_get("indexed_at")?,
    })
}

impl LibraryStore {
    /// Insert or update a local track. Existing remote streaming fields are preserved
    /// when the incoming scan has no remote source, so Syncthing upgrades are seamless.
    pub async fn upsert_local_track(&self, track: &LocalTrack) -> Result<()> {
        let indexed_at = if track.indexed_at.is_empty() {
            now_rfc3339()
        } else {
            track.indexed_at.clone()
        };
        let artists_json = serde_json::to_string(&track.artists)?;
        let norm_artist = normalize_artist(&track.artist());
        let norm_title = normalize_title(&track.title);
        sqlx::query(
            "INSERT INTO local_tracks (
                id, rel_path, title, artists_json, artist, album, album_artist,
                track_no, disc_no, year, duration_ms, has_artwork, content_sha256,
                mtime, remote_track_id, remote_audio_url, norm_artist, norm_title,
                indexed_at
            ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            ON CONFLICT(id) DO UPDATE SET
                rel_path = excluded.rel_path,
                title = excluded.title,
                artists_json = excluded.artists_json,
                artist = excluded.artist,
                album = excluded.album,
                album_artist = excluded.album_artist,
                track_no = excluded.track_no,
                disc_no = excluded.disc_no,
                year = excluded.year,
                duration_ms = excluded.duration_ms,
                has_artwork = excluded.has_artwork,
                content_sha256 = excluded.content_sha256,
                mtime = excluded.mtime,
                remote_track_id = COALESCE(excluded.remote_track_id, local_tracks.remote_track_id),
                remote_audio_url = COALESCE(excluded.remote_audio_url, local_tracks.remote_audio_url),
                norm_artist = excluded.norm_artist,
                norm_title = excluded.norm_title,
                indexed_at = excluded.indexed_at",
        )
        .bind(&track.id)
        .bind(&track.rel_path)
        .bind(&track.title)
        .bind(&artists_json)
        .bind(track.artist())
        .bind(&track.album)
        .bind(&track.album_artist)
        .bind(track.track_no.map(i64::from))
        .bind(track.disc_no.map(i64::from))
        .bind(track.year.map(i64::from))
        .bind(track.duration_ms as i64)
        .bind(i64::from(track.has_artwork))
        .bind(&track.content_sha256)
        .bind(track.mtime as i64)
        .bind(&track.remote_track_id)
        .bind(&track.remote_audio_url)
        .bind(norm_artist)
        .bind(norm_title)
        .bind(indexed_at)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Attach or replace Spotify/Syncthing remote streaming metadata for a local track.
    pub async fn set_remote_source(
        &self,
        id: &str,
        remote_track_id: Option<&str>,
        remote_audio_url: Option<&str>,
    ) -> Result<bool> {
        let result = sqlx::query(
            "UPDATE local_tracks SET remote_track_id = ?, remote_audio_url = ? WHERE id = ?",
        )
        .bind(remote_track_id)
        .bind(remote_audio_url)
        .bind(id)
        .execute(&self.pool)
        .await?;
        Ok(result.rows_affected() > 0)
    }

    pub async fn local_track_by_remote_id(
        &self,
        remote_track_id: &str,
    ) -> Result<Option<LocalTrack>> {
        let query = format!(
            "SELECT {TRACK_COLUMNS} FROM local_tracks WHERE remote_track_id = ? ORDER BY rel_path LIMIT 1"
        );
        let row = sqlx::query(&query)
            .bind(remote_track_id)
            .fetch_optional(&self.pool)
            .await?;
        row.as_ref().map(row_to_local_track).transpose()
    }

    pub async fn get_local_track(&self, id: &str) -> Result<Option<LocalTrack>> {
        let query = format!("SELECT {TRACK_COLUMNS} FROM local_tracks WHERE id = ?");
        let row = sqlx::query(&query)
            .bind(id)
            .fetch_optional(&self.pool)
            .await?;
        row.as_ref().map(row_to_local_track).transpose()
    }

    pub async fn local_track_by_rel_path(&self, rel_path: &str) -> Result<Option<LocalTrack>> {
        let query = format!("SELECT {TRACK_COLUMNS} FROM local_tracks WHERE rel_path = ?");
        let row = sqlx::query(&query)
            .bind(rel_path)
            .fetch_optional(&self.pool)
            .await?;
        row.as_ref().map(row_to_local_track).transpose()
    }

    pub async fn list_local_tracks(&self) -> Result<Vec<LocalTrack>> {
        let query = format!("SELECT {TRACK_COLUMNS} FROM local_tracks ORDER BY rel_path");
        let rows = sqlx::query(&query).fetch_all(&self.pool).await?;
        rows.iter().map(row_to_local_track).collect()
    }

    pub async fn search_local_tracks(&self, query: &str) -> Result<Vec<LocalTrack>> {
        let needle = format!("%{}%", query.trim().to_lowercase());
        let sql = format!(
            "SELECT {TRACK_COLUMNS} FROM local_tracks
             WHERE lower(title) LIKE ? OR lower(artist) LIKE ?
                OR lower(COALESCE(album, '')) LIKE ?
             ORDER BY rel_path"
        );
        let rows = sqlx::query(&sql)
            .bind(&needle)
            .bind(&needle)
            .bind(&needle)
            .fetch_all(&self.pool)
            .await?;
        rows.iter().map(row_to_local_track).collect()
    }

    pub async fn remove_local_track_by_rel_path(&self, rel_path: &str) -> Result<bool> {
        let result = sqlx::query("DELETE FROM local_tracks WHERE rel_path = ?")
            .bind(rel_path)
            .execute(&self.pool)
            .await?;
        Ok(result.rows_affected() > 0)
    }

    pub async fn remove_local_track(&self, id: &str) -> Result<bool> {
        let result = sqlx::query("DELETE FROM local_tracks WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(result.rows_affected() > 0)
    }

    pub async fn count_local_tracks(&self) -> Result<usize> {
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM local_tracks")
            .fetch_one(&self.pool)
            .await?;
        Ok(count.max(0) as usize)
    }
}
