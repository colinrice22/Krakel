use crate::cache::now_secs;
use crate::client::{
    playlist_id, playlist_items_path, search_params, SpotifyClient, TTL_LIKED, TTL_ME,
    TTL_PLAYLISTS, TTL_PLAYLIST_ITEMS, TTL_RECENT, TTL_SAVED, TTL_SEARCH,
};
use crate::error::WebApiError;
use crate::search::{SearchResponse, SearchTracksPage};
use crate::types::{
    ArtistPage, FollowingPage, LibraryItem, Paged, PlayHistoryItem, PlaylistItem, PlaylistSummary,
    SavedAlbum, SimplifiedAlbum, SimplifiedArtist, SpotifyProfile,
};

impl SpotifyClient {
    pub async fn me(&self) -> Result<SpotifyProfile, WebApiError> {
        self.cached_json("me", "/me", &[], TTL_ME).await
    }

    pub async fn search_best_match(
        &self,
        query: &str,
        limit: u8,
    ) -> Result<SearchResponse, WebApiError> {
        let key = format!("search:all:{}:{query}", limit.clamp(1, 10));
        self.cached_json(&key, "/search", &search_params(query, limit), TTL_SEARCH)
            .await
    }

    pub async fn search_tracks(
        &self,
        query: &str,
        limit: u8,
    ) -> Result<SearchTracksPage, WebApiError> {
        let limit = limit.clamp(1, 10);
        let key = format!("search:track:{limit}:{query}");
        let params = vec![
            ("q", query.to_string()),
            ("type", "track".to_string()),
            ("limit", limit.to_string()),
        ];
        let response: SearchResponse = self
            .cached_json(&key, "/search", &params, TTL_SEARCH)
            .await?;
        Ok(response.tracks)
    }

    pub async fn liked_songs(
        &self,
        limit: u8,
        offset: u32,
    ) -> Result<Paged<LibraryItem>, WebApiError> {
        let key = format!("liked_songs:{limit}:{offset}");
        let params = [("limit", limit.to_string()), ("offset", offset.to_string())];
        self.cached_json(&key, "/me/tracks", &params, TTL_LIKED)
            .await
    }

    /// Legacy name kept for Spike 1 callers; Dec 2026 uses `GET /me/tracks`.
    pub async fn saved_tracks(
        &self,
        limit: u8,
        offset: u32,
    ) -> Result<Paged<LibraryItem>, WebApiError> {
        self.liked_songs(limit, offset).await
    }

    /// Compatibility alias; `/me/library` returns 405, so this hits `/me/tracks`.
    pub async fn library(&self, limit: u8, offset: u32) -> Result<Paged<LibraryItem>, WebApiError> {
        self.liked_songs(limit, offset).await
    }

    pub async fn me_playlists(&self, limit: u8) -> Result<Paged<PlaylistSummary>, WebApiError> {
        let limit = limit.clamp(1, 50);
        let key = format!("me_playlists:{limit}");
        self.cached_json(
            &key,
            "/me/playlists",
            &[("limit", limit.to_string())],
            TTL_PLAYLISTS,
        )
        .await
    }

    pub async fn me_albums(
        &self,
        limit: u8,
        offset: u32,
    ) -> Result<Paged<SavedAlbum>, WebApiError> {
        let key = format!("me_albums:{limit}:{offset}");
        let params = [("limit", limit.to_string()), ("offset", offset.to_string())];
        self.cached_json(&key, "/me/albums", &params, TTL_SAVED)
            .await
    }

    pub async fn saved_albums(
        &self,
        limit: u8,
        offset: u32,
    ) -> Result<Paged<SavedAlbum>, WebApiError> {
        self.me_albums(limit, offset).await
    }

    pub async fn followed_artists(
        &self,
        limit: u8,
    ) -> Result<Paged<SimplifiedArtist>, WebApiError> {
        let limit = limit.clamp(1, 50);
        let key = format!("following:artists:{limit}");
        let params = [("type", "artist".to_string()), ("limit", limit.to_string())];
        let page: FollowingPage = self
            .cached_json(&key, "/me/following", &params, TTL_SAVED)
            .await?;
        Ok(page.artists)
    }

    pub async fn recently_played(&self, limit: u8) -> Result<Paged<PlayHistoryItem>, WebApiError> {
        let limit = limit.clamp(1, 50);
        let key = format!("recently_played:{limit}");
        self.cached_json(
            &key,
            "/me/player/recently-played",
            &[("limit", limit.to_string())],
            TTL_RECENT,
        )
        .await
    }

    /// Fetch playlist items with snapshot validation before refetching stale pages.
    pub async fn playlist_items(
        &self,
        playlist: &str,
        limit: u8,
        offset: u32,
    ) -> Result<Paged<PlaylistItem>, WebApiError> {
        let id = playlist_id(playlist).to_string();
        let path = playlist_items_path(playlist);
        let key = format!("playlist_items:{id}:{limit}:{offset}");
        let params = [("limit", limit.to_string()), ("offset", offset.to_string())];
        let cached = match &self.cache {
            Some(cache) => cache.get(&key).await.ok().flatten(),
            None => None,
        };
        if let Some(entry) = &cached {
            if entry.is_fresh(now_secs()) {
                return Self::decode(&entry.payload, &path);
            }
        }
        if self.quota_breaker_active().await {
            return match cached {
                Some(entry) => Self::decode(&entry.payload, &path),
                None => Err(WebApiError::QuotaExceeded),
            };
        }
        let mut snapshot_hint: Option<String> = None;
        if let Some(entry) = &cached {
            if let Some(cached_snapshot) = entry.snapshot_id.clone() {
                let meta_path = format!("/playlists/{id}");
                match self.get_typed::<PlaylistSummary>(&meta_path, &[]).await {
                    Ok(meta) => {
                        if meta.snapshot_id.as_deref() == Some(cached_snapshot.as_str()) {
                            if let Some(cache) = &self.cache {
                                let _ = cache
                                    .put(
                                        &key,
                                        &entry.payload,
                                        TTL_PLAYLIST_ITEMS,
                                        entry.snapshot_id.as_deref(),
                                    )
                                    .await;
                            }
                            return Self::decode(&entry.payload, &path);
                        }
                        snapshot_hint = meta.snapshot_id;
                    }
                    Err(WebApiError::QuotaExceeded) => {
                        return Self::decode(&entry.payload, &path);
                    }
                    Err(WebApiError::ReauthRequired) => return Err(WebApiError::ReauthRequired),
                    Err(_) => {}
                }
            }
        }
        match self.get_raw(&path, &params).await {
            Ok(text) => {
                let parsed: Paged<PlaylistItem> = Self::decode(&text, &path)?;
                let snapshot = parsed.snapshot_id.clone().or(snapshot_hint);
                if let Some(cache) = &self.cache {
                    let _ = cache
                        .put(&key, &text, TTL_PLAYLIST_ITEMS, snapshot.as_deref())
                        .await;
                }
                Ok(parsed)
            }
            Err(WebApiError::QuotaExceeded) => match cached {
                Some(entry) => Self::decode(&entry.payload, &path),
                None => Err(WebApiError::QuotaExceeded),
            },
            Err(err) => Err(err),
        }
    }

    pub async fn artist_albums(
        &self,
        artist_id: &str,
    ) -> Result<Vec<SimplifiedAlbum>, WebApiError> {
        let key = format!("artist_albums:{artist_id}");
        let path = format!("/artists/{artist_id}/albums");
        let params = [
            ("include_groups", "album,single".to_string()),
            ("limit", "50".to_string()),
        ];
        let page: Paged<SimplifiedAlbum> =
            self.cached_json(&key, &path, &params, TTL_SAVED).await?;
        Ok(page.items)
    }

    pub async fn artist_page(
        &self,
        artist_id: &str,
        artist_name: &str,
    ) -> Result<ArtistPage, WebApiError> {
        let albums = self.artist_albums(artist_id).await?;
        let escaped = artist_name.replace('"', "\\\"");
        let query = format!("artist:\"{escaped}\"");
        let tracks = self.search_tracks(&query, 10).await?;
        Ok(ArtistPage {
            albums,
            top_tracks: tracks.items,
        })
    }
}
