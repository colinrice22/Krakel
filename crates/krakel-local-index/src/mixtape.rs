use krakel_model::{Mixtape, MixtapeItem};
use sqlx::Row;

use crate::error::{IndexError, Result};
use crate::records::{KrakelMixtapeFile, KRAKEL_MIXTAPE_FORMAT};
use crate::util::now_rfc3339;
use crate::LibraryStore;

fn item_to_parts(item: &MixtapeItem) -> (&'static str, &str) {
    match item {
        MixtapeItem::SpotifyUri(uri) => ("spotify_uri", uri),
        MixtapeItem::LocalTrackId(id) => ("local_track_id", id),
    }
}

fn parts_to_item(kind: &str, value: String) -> Result<MixtapeItem> {
    match kind {
        "spotify_uri" => Ok(MixtapeItem::SpotifyUri(value)),
        "local_track_id" => Ok(MixtapeItem::LocalTrackId(value)),
        other => Err(IndexError::Message(format!(
            "unknown mixtape item kind: {other}"
        ))),
    }
}

impl LibraryStore {
    /// Create a new empty mixtape. Fails if the id already exists.
    pub async fn create_mixtape(&self, id: &str, name: &str) -> Result<Mixtape> {
        if self.get_mixtape(id).await?.is_some() {
            return Err(IndexError::Message(format!("mixtape already exists: {id}")));
        }
        let now = now_rfc3339();
        sqlx::query("INSERT INTO mixtapes (id, name, created_at, updated_at) VALUES (?, ?, ?, ?)")
            .bind(id)
            .bind(name)
            .bind(&now)
            .bind(&now)
            .execute(&self.pool)
            .await?;
        Ok(Mixtape::new(id, name))
    }

    pub async fn get_mixtape(&self, id: &str) -> Result<Option<Mixtape>> {
        let row = sqlx::query("SELECT id, name FROM mixtapes WHERE id = ?")
            .bind(id)
            .fetch_optional(&self.pool)
            .await?;
        let Some(row) = row else {
            return Ok(None);
        };
        let id: String = row.try_get("id")?;
        let name: String = row.try_get("name")?;
        let items = self.load_mixtape_items(&id).await?;
        Ok(Some(Mixtape { id, name, items }))
    }

    async fn load_mixtape_items(&self, mixtape_id: &str) -> Result<Vec<MixtapeItem>> {
        let rows = sqlx::query(
            "SELECT item_kind, item_value FROM mixtape_items
             WHERE mixtape_id = ? ORDER BY position ASC",
        )
        .bind(mixtape_id)
        .fetch_all(&self.pool)
        .await?;
        let mut items = Vec::with_capacity(rows.len());
        for row in rows {
            let kind: String = row.try_get("item_kind")?;
            let value: String = row.try_get("item_value")?;
            items.push(parts_to_item(&kind, value)?);
        }
        Ok(items)
    }

    pub async fn list_mixtapes(&self) -> Result<Vec<Mixtape>> {
        let rows = sqlx::query("SELECT id FROM mixtapes ORDER BY updated_at DESC, name ASC")
            .fetch_all(&self.pool)
            .await?;
        let mut mixtapes = Vec::with_capacity(rows.len());
        for row in rows {
            let id: String = row.try_get("id")?;
            if let Some(mixtape) = self.get_mixtape(&id).await? {
                mixtapes.push(mixtape);
            }
        }
        Ok(mixtapes)
    }

    pub async fn rename_mixtape(&self, id: &str, name: &str) -> Result<bool> {
        let result = sqlx::query("UPDATE mixtapes SET name = ?, updated_at = ? WHERE id = ?")
            .bind(name)
            .bind(now_rfc3339())
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(result.rows_affected() > 0)
    }

    pub async fn delete_mixtape(&self, id: &str) -> Result<bool> {
        let result = sqlx::query("DELETE FROM mixtapes WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(result.rows_affected() > 0)
    }

    pub async fn add_mixtape_item(&self, mixtape_id: &str, item: &MixtapeItem) -> Result<usize> {
        if self.get_mixtape(mixtape_id).await?.is_none() {
            return Err(IndexError::Message(format!(
                "mixtape not found: {mixtape_id}"
            )));
        }
        let mut tx = self.pool.begin().await?;
        let next_pos: i64 = sqlx::query_scalar(
            "SELECT COALESCE(MAX(position), -1) + 1 FROM mixtape_items WHERE mixtape_id = ?",
        )
        .bind(mixtape_id)
        .fetch_one(&mut *tx)
        .await?;
        let (kind, value) = item_to_parts(item);
        sqlx::query(
            "INSERT INTO mixtape_items (mixtape_id, position, item_kind, item_value)
             VALUES (?, ?, ?, ?)",
        )
        .bind(mixtape_id)
        .bind(next_pos)
        .bind(kind)
        .bind(value)
        .execute(&mut *tx)
        .await?;
        sqlx::query("UPDATE mixtapes SET updated_at = ? WHERE id = ?")
            .bind(now_rfc3339())
            .bind(mixtape_id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok((next_pos + 1) as usize)
    }

    pub async fn remove_mixtape_item(&self, mixtape_id: &str, index: usize) -> Result<bool> {
        let Some(mixtape) = self.get_mixtape(mixtape_id).await? else {
            return Ok(false);
        };
        if index >= mixtape.items.len() {
            return Ok(false);
        }
        let mut items = mixtape.items;
        items.remove(index);
        self.replace_mixtape_items(mixtape_id, &items).await?;
        Ok(true)
    }

    pub async fn move_mixtape_item(
        &self,
        mixtape_id: &str,
        from: usize,
        to: usize,
    ) -> Result<bool> {
        let Some(mixtape) = self.get_mixtape(mixtape_id).await? else {
            return Ok(false);
        };
        let len = mixtape.items.len();
        if from >= len || to >= len {
            return Ok(false);
        }
        let mut items = mixtape.items;
        let item = items.remove(from);
        items.insert(to, item);
        self.replace_mixtape_items(mixtape_id, &items).await?;
        Ok(true)
    }

    pub async fn reorder_mixtape(&self, mixtape_id: &str, items: &[MixtapeItem]) -> Result<bool> {
        if self.get_mixtape(mixtape_id).await?.is_none() {
            return Ok(false);
        }
        self.replace_mixtape_items(mixtape_id, items).await?;
        Ok(true)
    }

    pub async fn replace_mixtape_items(
        &self,
        mixtape_id: &str,
        items: &[MixtapeItem],
    ) -> Result<()> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("DELETE FROM mixtape_items WHERE mixtape_id = ?")
            .bind(mixtape_id)
            .execute(&mut *tx)
            .await?;
        for (index, item) in items.iter().enumerate() {
            let (kind, value) = item_to_parts(item);
            sqlx::query(
                "INSERT INTO mixtape_items (mixtape_id, position, item_kind, item_value)
                 VALUES (?, ?, ?, ?)",
            )
            .bind(mixtape_id)
            .bind(index as i64)
            .bind(kind)
            .bind(value)
            .execute(&mut *tx)
            .await?;
        }
        sqlx::query("UPDATE mixtapes SET updated_at = ? WHERE id = ?")
            .bind(now_rfc3339())
            .bind(mixtape_id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }

    /// Export a mixtape as a `.krakel` JSON document.
    pub async fn export_krakel(&self, mixtape_id: &str) -> Result<String> {
        let Some(mixtape) = self.get_mixtape(mixtape_id).await? else {
            return Err(IndexError::Message(format!(
                "mixtape not found: {mixtape_id}"
            )));
        };
        let document = KrakelMixtapeFile::new(mixtape);
        Ok(serde_json::to_string_pretty(&document)?)
    }

    /// Import a `.krakel` JSON document, optionally overriding the stored id.
    pub async fn import_krakel(&self, json: &str, override_id: Option<&str>) -> Result<Mixtape> {
        let mut document: KrakelMixtapeFile = serde_json::from_str(json)?;
        if !document.format.is_empty() && document.format != KRAKEL_MIXTAPE_FORMAT {
            return Err(IndexError::Message(format!(
                "unexpected krakel mixtape format: {}",
                document.format
            )));
        }
        if document.mixtape.id.is_empty() {
            document.mixtape.id = format!("mix_{}", crate::util::sha256_hex(json.as_bytes()));
            document.mixtape.id.truncate(20);
        }
        if let Some(id) = override_id {
            document.mixtape.id = id.to_string();
        }
        self.save_mixtape(&document.mixtape).await?;
        Ok(document.mixtape)
    }

    /// Insert or replace a full mixtape and its ordered items.
    pub async fn save_mixtape(&self, mixtape: &Mixtape) -> Result<()> {
        let now = now_rfc3339();
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "INSERT INTO mixtapes (id, name, created_at, updated_at)
             VALUES (?, ?, ?, ?)
             ON CONFLICT(id) DO UPDATE SET name = excluded.name, updated_at = excluded.updated_at",
        )
        .bind(&mixtape.id)
        .bind(&mixtape.name)
        .bind(&now)
        .bind(&now)
        .execute(&mut *tx)
        .await?;
        sqlx::query("DELETE FROM mixtape_items WHERE mixtape_id = ?")
            .bind(&mixtape.id)
            .execute(&mut *tx)
            .await?;
        for (index, item) in mixtape.items.iter().enumerate() {
            let (kind, value) = item_to_parts(item);
            sqlx::query(
                "INSERT INTO mixtape_items (mixtape_id, position, item_kind, item_value)
                 VALUES (?, ?, ?, ?)",
            )
            .bind(&mixtape.id)
            .bind(index as i64)
            .bind(kind)
            .bind(value)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }
}
