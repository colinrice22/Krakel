use serde::Deserialize;

use crate::client::{collect_strings, SpotifyClient, TTL_BATCH};
use crate::error::WebApiError;
use crate::types::{SimplifiedAlbum, SimplifiedArtist, SpotifyTrack};

#[derive(Debug, Default, Deserialize)]
struct BatchTracks {
    #[serde(default)]
    tracks: Vec<Option<SpotifyTrack>>,
}

#[derive(Debug, Default, Deserialize)]
struct BatchAlbums {
    #[serde(default)]
    albums: Vec<Option<SimplifiedAlbum>>,
}

#[derive(Debug, Default, Deserialize)]
struct BatchArtists {
    #[serde(default)]
    artists: Vec<Option<SimplifiedArtist>>,
}

impl SpotifyClient {
    pub async fn tracks<I, S>(&self, ids: I) -> Result<Vec<SpotifyTrack>, WebApiError>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let ids = collect_strings(ids);
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let joined = ids.join(",");
        let key = format!("batch:tracks:{joined}");
        let page: BatchTracks = self
            .cached_json(&key, "/tracks", &[("ids", joined)], TTL_BATCH)
            .await?;
        Ok(page.tracks.into_iter().flatten().collect())
    }

    pub async fn albums<I, S>(&self, ids: I) -> Result<Vec<SimplifiedAlbum>, WebApiError>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let ids = collect_strings(ids);
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let joined = ids.join(",");
        let key = format!("batch:albums:{joined}");
        let page: BatchAlbums = self
            .cached_json(&key, "/albums", &[("ids", joined)], TTL_BATCH)
            .await?;
        Ok(page.albums.into_iter().flatten().collect())
    }

    pub async fn artists<I, S>(&self, ids: I) -> Result<Vec<SimplifiedArtist>, WebApiError>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let ids = collect_strings(ids);
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let joined = ids.join(",");
        let key = format!("batch:artists:{joined}");
        let page: BatchArtists = self
            .cached_json(&key, "/artists", &[("ids", joined)], TTL_BATCH)
            .await?;
        Ok(page.artists.into_iter().flatten().collect())
    }
}
