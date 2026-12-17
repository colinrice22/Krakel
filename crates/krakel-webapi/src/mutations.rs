use reqwest::Method;
use serde_json::{json, Value};

use crate::client::{collect_strings, playlist_id, playlist_items_path, SpotifyClient, TTL_LIKED};
use crate::error::WebApiError;
use crate::types::PlaylistSummary;

fn snapshot_from_text(text: &str) -> Option<String> {
    let value: Value = serde_json::from_str(text).ok()?;
    value
        .get("snapshot_id")
        .and_then(Value::as_str)
        .map(str::to_string)
}

impl SpotifyClient {
    pub async fn save_library<I, S>(&self, uris: I) -> Result<(), WebApiError>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let uris = collect_strings(uris);
        if uris.is_empty() {
            return Ok(());
        }
        let params = [("uris", uris.join(","))];
        self.send_json(Method::PUT, "/me/library", &params, None)
            .await?;
        if let Some(cache) = &self.cache {
            let _ = cache.update_liked_delta(&uris, &[], TTL_LIKED).await;
        }
        Ok(())
    }

    pub async fn remove_library<I, S>(&self, uris: I) -> Result<(), WebApiError>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let uris = collect_strings(uris);
        if uris.is_empty() {
            return Ok(());
        }
        let params = [("uris", uris.join(","))];
        self.send_json(Method::DELETE, "/me/library", &params, None)
            .await?;
        if let Some(cache) = &self.cache {
            let _ = cache.update_liked_delta(&[], &uris, TTL_LIKED).await;
        }
        Ok(())
    }

    pub async fn save_liked<I, S>(&self, uris: I) -> Result<(), WebApiError>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        self.save_library(uris).await
    }

    pub async fn remove_liked<I, S>(&self, uris: I) -> Result<(), WebApiError>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        self.remove_library(uris).await
    }

    pub async fn library_contains<I, S>(&self, uris: I) -> Result<Vec<bool>, WebApiError>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let uris = collect_strings(uris);
        if uris.is_empty() {
            return Ok(Vec::new());
        }
        let params = [("uris", uris.join(","))];
        self.get_typed("/me/library/contains", &params).await
    }

    pub async fn create_playlist(&self, name: &str) -> Result<PlaylistSummary, WebApiError> {
        self.create_playlist_full(name, None, None).await
    }

    pub async fn create_playlist_full(
        &self,
        name: &str,
        description: Option<&str>,
        public: Option<bool>,
    ) -> Result<PlaylistSummary, WebApiError> {
        let mut body = json!({ "name": name });
        if let Some(description) = description {
            body["description"] = json!(description);
        }
        if let Some(public) = public {
            body["public"] = json!(public);
        }
        let text = self
            .send_json(Method::POST, "/me/playlists", &[], Some(&body))
            .await?;
        if let Some(cache) = &self.cache {
            let _ = cache.invalidate_prefix("me_playlists:").await;
        }
        Self::decode(&text, "/me/playlists")
    }

    pub async fn add_playlist_items<I, S>(
        &self,
        playlist: &str,
        uris: I,
    ) -> Result<Option<String>, WebApiError>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let uris = collect_strings(uris);
        if uris.is_empty() {
            return Ok(None);
        }
        let id = playlist_id(playlist).to_string();
        let path = playlist_items_path(playlist);
        let body = json!({ "uris": uris });
        let text = self
            .send_json(Method::POST, &path, &[], Some(&body))
            .await?;
        self.invalidate_playlist_items(&id).await;
        Ok(snapshot_from_text(&text))
    }

    pub async fn remove_playlist_items<I, S>(
        &self,
        playlist: &str,
        uris: I,
    ) -> Result<Option<String>, WebApiError>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let uris = collect_strings(uris);
        if uris.is_empty() {
            return Ok(None);
        }
        let id = playlist_id(playlist).to_string();
        let path = playlist_items_path(playlist);
        let items: Vec<Value> = uris.iter().map(|uri| json!({ "uri": uri })).collect();
        let body = json!({ "items": items });
        let text = self
            .send_json(Method::DELETE, &path, &[], Some(&body))
            .await?;
        self.invalidate_playlist_items(&id).await;
        Ok(snapshot_from_text(&text))
    }

    pub async fn reorder_playlist_items(
        &self,
        playlist: &str,
        range_start: u32,
        insert_before: u32,
        range_length: Option<u32>,
        snapshot_id: Option<&str>,
    ) -> Result<Option<String>, WebApiError> {
        let id = playlist_id(playlist).to_string();
        let path = playlist_items_path(playlist);
        let mut body = json!({
            "range_start": range_start,
            "insert_before": insert_before,
            "range_length": range_length.unwrap_or(1),
        });
        if let Some(snapshot_id) = snapshot_id {
            body["snapshot_id"] = json!(snapshot_id);
        }
        let text = self.send_json(Method::PUT, &path, &[], Some(&body)).await?;
        self.invalidate_playlist_items(&id).await;
        Ok(snapshot_from_text(&text))
    }

    pub async fn move_playlist_item(
        &self,
        playlist: &str,
        from: u32,
        to: u32,
        snapshot_id: Option<&str>,
    ) -> Result<Option<String>, WebApiError> {
        self.reorder_playlist_items(playlist, from, to, Some(1), snapshot_id)
            .await
    }

    async fn invalidate_playlist_items(&self, id: &str) {
        if let Some(cache) = &self.cache {
            let _ = cache
                .invalidate_prefix(&format!("playlist_items:{id}:"))
                .await;
        }
    }
}
