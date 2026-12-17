use serde::{Deserialize, Serialize};
use serde_json::Value;

use krakel_model::{AudioSource, Track};

pub use crate::search::SearchResponse;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SpotifyProfile {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub product: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub country: Option<String>,
}

#[derive(Deserialize)]
struct SpotifyProfileWire {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    account_id: Option<String>,
    #[serde(default)]
    display_name: Option<String>,
    #[serde(default)]
    email: Option<String>,
    #[serde(default)]
    product: Option<String>,
    #[serde(default)]
    country: Option<String>,
}

impl<'de> Deserialize<'de> for SpotifyProfile {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let wire = SpotifyProfileWire::deserialize(deserializer)?;
        Ok(Self {
            id: wire.account_id.or(wire.id).unwrap_or_default(),
            display_name: wire.display_name,
            email: wire.email,
            product: wire.product,
            country: wire.country,
        })
    }
}

impl SpotifyProfile {
    pub fn collection_uri(&self) -> String {
        format!("spotify:user:{}:collection", self.id)
    }
}

fn deserialize_items_skipping_nulls<'de, D, T>(deserializer: D) -> Result<Vec<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    let items: Vec<Option<T>> = Vec::deserialize(deserializer)?;
    Ok(items.into_iter().flatten().collect())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(bound(deserialize = "T: Deserialize<'de>"))]
pub struct Paged<T> {
    #[serde(default, deserialize_with = "deserialize_items_skipping_nulls")]
    pub items: Vec<T>,
    #[serde(default)]
    pub total: u32,
    #[serde(default)]
    pub limit: u32,
    #[serde(default)]
    pub offset: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snapshot_id: Option<String>,
}

impl<T> Default for Paged<T> {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            total: 0,
            limit: 0,
            offset: 0,
            next: None,
            snapshot_id: None,
        }
    }
}

impl<T> Paged<T> {
    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpotifyImage {
    pub url: String,
    #[serde(default)]
    pub height: Option<u32>,
    #[serde(default)]
    pub width: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimplifiedArtist {
    #[serde(default)]
    pub id: Option<String>,
    pub name: String,
    #[serde(default)]
    pub uri: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimplifiedAlbum {
    #[serde(default)]
    pub id: Option<String>,
    pub name: String,
    #[serde(default)]
    pub uri: Option<String>,
    #[serde(default)]
    pub images: Vec<SpotifyImage>,
    #[serde(default)]
    pub artists: Vec<SimplifiedArtist>,
    #[serde(default)]
    pub album_group: Option<String>,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub album_type: Option<String>,
    #[serde(default)]
    pub release_date: Option<String>,
    #[serde(default)]
    pub total_tracks: Option<u32>,
}

impl SimplifiedAlbum {
    pub fn cover_url(&self) -> Option<String> {
        self.images.first().map(|image| image.url.clone())
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpotifyTrack {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub uri: Option<String>,
    pub name: String,
    #[serde(default)]
    pub artists: Vec<SimplifiedArtist>,
    #[serde(default)]
    pub album: Option<SimplifiedAlbum>,
    #[serde(default)]
    pub duration_ms: u64,
    #[serde(default)]
    pub explicit: bool,
    #[serde(default)]
    pub is_local: bool,
    #[serde(default)]
    pub is_playable: Option<bool>,
}

impl SpotifyTrack {
    pub fn uri_or_id(&self) -> Option<String> {
        self.uri
            .clone()
            .or_else(|| self.id.as_ref().map(|id| format!("spotify:track:{id}")))
    }

    pub fn to_track(&self) -> Option<Track> {
        let uri = self.uri_or_id()?;
        let mut track = Track::new(
            uri,
            self.name.clone(),
            self.artists
                .iter()
                .map(|artist| artist.name.clone())
                .collect(),
        );
        track.artist_uris = self
            .artists
            .iter()
            .filter_map(|artist| artist.uri.clone())
            .collect();
        if let Some(album) = &self.album {
            track.album = Some(album.name.clone());
            track.album_uri = album.uri.clone();
            track.cover_url = album.cover_url();
        }
        track.duration_ms = self.duration_ms;
        track.is_explicit = self.explicit;
        track.is_local = self.is_local;
        track.is_playable = self.is_playable.unwrap_or(true);
        track.source = if self.is_local {
            AudioSource::Local
        } else {
            AudioSource::Spotify
        };
        Some(track)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaylistOwner {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub display_name: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaylistItemsRef {
    #[serde(default)]
    pub total: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaylistSummary {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub uri: Option<String>,
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub images: Vec<SpotifyImage>,
    #[serde(default)]
    pub owner: Option<PlaylistOwner>,
    #[serde(default)]
    pub items: Option<PlaylistItemsRef>,
    #[serde(default)]
    pub tracks: Option<PlaylistItemsRef>,
    #[serde(default)]
    pub snapshot_id: Option<String>,
    #[serde(default)]
    pub public: Option<bool>,
}

impl PlaylistSummary {
    pub fn uri_or_id(&self) -> Option<String> {
        self.uri
            .clone()
            .or_else(|| self.id.as_ref().map(|id| format!("spotify:playlist:{id}")))
    }

    pub fn track_count(&self) -> Option<u32> {
        self.items
            .as_ref()
            .or(self.tracks.as_ref())
            .map(|items| items.total)
    }
}

/// Entry returned by `/me/library` (supports both legacy `track` and new `item` shapes).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct LibraryItem {
    #[serde(default)]
    pub added_at: Option<String>,
    #[serde(default)]
    pub track: Option<SpotifyTrack>,
    #[serde(default)]
    pub item: Option<SpotifyTrack>,
    #[serde(default)]
    pub uri: Option<String>,
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, Value>,
}

impl LibraryItem {
    pub fn best_track(&self) -> Option<&SpotifyTrack> {
        self.track.as_ref().or(self.item.as_ref())
    }

    pub fn uri(&self) -> Option<String> {
        self.best_track()
            .and_then(SpotifyTrack::uri_or_id)
            .or_else(|| self.uri.clone())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct PlaylistItem {
    #[serde(default)]
    pub added_at: Option<String>,
    #[serde(default)]
    pub track: Option<SpotifyTrack>,
    #[serde(default)]
    pub item: Option<SpotifyTrack>,
}

impl PlaylistItem {
    pub fn best_track(&self) -> Option<&SpotifyTrack> {
        self.track.as_ref().or(self.item.as_ref())
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayHistoryItem {
    pub track: SpotifyTrack,
    #[serde(default)]
    pub played_at: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedAlbum {
    #[serde(default)]
    pub added_at: Option<String>,
    #[serde(default)]
    pub album: SimplifiedAlbum,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FollowingPage {
    #[serde(default)]
    pub artists: Paged<SimplifiedArtist>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtistPage {
    #[serde(default)]
    pub albums: Vec<SimplifiedAlbum>,
    #[serde(default)]
    pub top_tracks: Vec<SpotifyTrack>,
}

#[cfg(test)]
mod tests;
