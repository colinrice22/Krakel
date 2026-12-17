use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::types::{PlaylistSummary, SimplifiedAlbum, SimplifiedArtist, SpotifyTrack};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchBestMatch {
    #[serde(default)]
    pub items: Vec<Value>,
}

impl SearchBestMatch {
    pub fn best_uri(&self) -> Option<String> {
        let item = self.items.first()?;
        item.get("uri")
            .and_then(Value::as_str)
            .or_else(|| {
                item.get("track")
                    .and_then(|track| track.get("uri"))
                    .and_then(Value::as_str)
            })
            .map(str::to_string)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct SearchTracksPage {
    #[serde(default)]
    pub items: Vec<SpotifyTrack>,
    #[serde(default)]
    pub total: Option<u32>,
}

fn deserialize_items_skipping_nulls<'de, D>(
    deserializer: D,
) -> Result<Vec<PlaylistSummary>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let items: Vec<Option<PlaylistSummary>> = Vec::deserialize(deserializer)?;
    Ok(items.into_iter().flatten().collect())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct SearchPlaylistsPage {
    #[serde(default, deserialize_with = "deserialize_items_skipping_nulls")]
    pub items: Vec<PlaylistSummary>,
    #[serde(default)]
    pub total: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct SearchArtistsPage {
    #[serde(default)]
    pub items: Vec<SimplifiedArtist>,
    #[serde(default)]
    pub total: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct SearchAlbumsPage {
    #[serde(default)]
    pub items: Vec<SimplifiedAlbum>,
    #[serde(default)]
    pub total: Option<u32>,
}

fn null_as_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de> + Default,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct SearchResponse {
    #[serde(default, deserialize_with = "null_as_default")]
    pub best_match: Option<SearchBestMatch>,
    #[serde(default, deserialize_with = "null_as_default")]
    pub tracks: SearchTracksPage,
    #[serde(default, deserialize_with = "null_as_default")]
    pub playlists: SearchPlaylistsPage,
    #[serde(default, deserialize_with = "null_as_default")]
    pub artists: SearchArtistsPage,
    #[serde(default, deserialize_with = "null_as_default")]
    pub albums: SearchAlbumsPage,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_best_match_extracts_uri() {
        let response: SearchResponse = serde_json::from_str(
            r#"{"best_match":{"items":[{"uri":"spotify:track:best"}]},"tracks":{"items":[{"id":"x","name":"X"}],"total":1}}"#,
        )
        .unwrap();
        assert_eq!(
            response.best_match.as_ref().unwrap().best_uri().as_deref(),
            Some("spotify:track:best")
        );
        assert_eq!(response.tracks.items.len(), 1);
    }

    #[test]
    fn search_playlists_skip_null_items() {
        let response: SearchResponse = serde_json::from_str(
            r#"{"playlists":{"items":[null,{"id":"p1","name":"Mix"}],"total":2}}"#,
        )
        .unwrap();
        assert_eq!(response.playlists.items.len(), 1);
        assert_eq!(response.playlists.items[0].id.as_deref(), Some("p1"));
    }

    #[test]
    fn best_match_can_wrap_track_uri() {
        let response: SearchResponse = serde_json::from_str(
            r#"{"best_match":{"items":[{"track":{"uri":"spotify:track:wrapped"}}]}}"#,
        )
        .unwrap();
        assert_eq!(
            response.best_match.as_ref().unwrap().best_uri().as_deref(),
            Some("spotify:track:wrapped")
        );
    }
}
