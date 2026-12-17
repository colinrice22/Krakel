use std::time::Duration;

use reqwest::Client;
use serde::de::DeserializeOwned;

use crate::types::{
    LibraryItem, Paged, PlayHistoryItem, PlaylistItem, PlaylistSummary, SearchResponse,
    SpotifyProfile,
};

#[derive(Debug, thiserror::Error)]
pub enum ApiError {
    #[error("HTTP request failed: {0}")]
    Request(#[from] reqwest::Error),
    #[error("Spotify returned {status} for {path}: {body}")]
    Status {
        status: u16,
        path: String,
        body: String,
    },
    #[error("invalid JSON from {path}: {source}")]
    Decode {
        path: String,
        source: serde_json::Error,
    },
}

fn truncate(body: &str, max_chars: usize) -> String {
    body.chars().take(max_chars).collect()
}

/// Normalize a playlist URI or raw ID into a raw ID.
pub fn playlist_id(value: &str) -> &str {
    value
        .strip_prefix("spotify:playlist:")
        .unwrap_or(value)
        .trim()
}

pub fn playlist_items_path(value: &str) -> String {
    format!("/playlists/{}/items", playlist_id(value))
}

pub fn search_params(query: &str, limit: u8) -> Vec<(&'static str, String)> {
    vec![
        ("q", query.to_string()),
        ("type", "track,album,artist,playlist".to_string()),
        ("best_match", "true".to_string()),
        ("limit", limit.clamp(1, 10).to_string()),
    ]
}

#[derive(Debug, Clone)]
pub struct SpotifyClient {
    http: Client,
    base_url: String,
    access_token: String,
}

impl SpotifyClient {
    pub fn new(access_token: impl Into<String>) -> Self {
        Self {
            http: Client::builder()
                .timeout(Duration::from_secs(20))
                .build()
                .unwrap_or_else(|_| Client::new()),
            base_url: "https://api.spotify.com/v1".to_string(),
            access_token: access_token.into(),
        }
    }

    pub fn with_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = base_url.into().trim_end_matches('/').to_string();
        self
    }

    pub fn with_http(mut self, http: Client) -> Self {
        self.http = http;
        self
    }

    pub fn set_access_token(&mut self, access_token: impl Into<String>) {
        self.access_token = access_token.into();
    }

    async fn get<T: DeserializeOwned>(
        &self,
        path: &str,
        query: &[(&str, String)],
    ) -> Result<T, ApiError> {
        let url = format!("{}{}", self.base_url, path);
        let mut request = self
            .http
            .get(url)
            .bearer_auth(&self.access_token)
            .header("Accept", "application/json");
        if !query.is_empty() {
            request = request.query(query);
        }
        let response = request.send().await?;
        let status = response.status();
        let text = response.text().await?;
        if !status.is_success() {
            return Err(ApiError::Status {
                status: status.as_u16(),
                path: path.to_string(),
                body: truncate(&text, 400),
            });
        }
        serde_json::from_str(&text).map_err(|source| ApiError::Decode {
            path: path.to_string(),
            source,
        })
    }

    pub async fn me(&self) -> Result<SpotifyProfile, ApiError> {
        self.get("/me", &[]).await
    }

    pub async fn search_best_match(
        &self,
        query: &str,
        limit: u8,
    ) -> Result<SearchResponse, ApiError> {
        self.get("/search", &search_params(query, limit)).await
    }

    pub async fn library(&self, limit: u8, offset: u32) -> Result<Paged<LibraryItem>, ApiError> {
        self.get(
            "/me/library",
            &[("limit", limit.to_string()), ("offset", offset.to_string())],
        )
        .await
    }

    pub async fn playlist_items(
        &self,
        playlist: &str,
        limit: u8,
        offset: u32,
    ) -> Result<Paged<PlaylistItem>, ApiError> {
        let path = playlist_items_path(playlist);
        self.get(
            &path,
            &[("limit", limit.to_string()), ("offset", offset.to_string())],
        )
        .await
    }

    pub async fn me_playlists(&self, limit: u8) -> Result<Paged<PlaylistSummary>, ApiError> {
        self.get(
            "/me/playlists",
            &[("limit", limit.clamp(1, 50).to_string())],
        )
        .await
    }

    pub async fn recently_played(&self, limit: u8) -> Result<Paged<PlayHistoryItem>, ApiError> {
        self.get(
            "/me/player/recently-played",
            &[("limit", limit.clamp(1, 50).to_string())],
        )
        .await
    }

    /// Legacy saved-tracks endpoint, used only as a fallback probe.
    pub async fn saved_tracks(
        &self,
        limit: u8,
        offset: u32,
    ) -> Result<Paged<LibraryItem>, ApiError> {
        self.get(
            "/me/tracks",
            &[("limit", limit.to_string()), ("offset", offset.to_string())],
        )
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn playlist_path_accepts_id_or_uri() {
        assert_eq!(playlist_items_path("abc123"), "/playlists/abc123/items");
        assert_eq!(
            playlist_items_path("spotify:playlist:abc123"),
            "/playlists/abc123/items"
        );
    }

    #[test]
    fn search_params_set_best_match_and_clamp_limit() {
        let params = search_params("jace wockhardt", 99);
        let map: std::collections::HashMap<_, _> = params.into_iter().collect();
        assert_eq!(map.get("best_match").map(String::as_str), Some("true"));
        assert_eq!(map.get("limit").map(String::as_str), Some("10"));
        assert_eq!(
            map.get("type").map(String::as_str),
            Some("track,album,artist,playlist")
        );
        assert_eq!(map.get("q").map(String::as_str), Some("jace wockhardt"));
    }
}
