use anyhow::{Context, Result};

use krakel_webapi::client::SpotifyClient;
use krakel_webapi::search::SearchBestMatch;
use krakel_webapi::types::{LibraryItem, PlaylistSummary, SpotifyTrack};

pub struct WebReport {
    pub account_id: String,
    pub collection_uri: String,
    pub sample_track_uri: Option<String>,
    pub liked_uris: Vec<String>,
    pub failures: Vec<String>,
}

fn playlist_id_from(uri: &str) -> Option<String> {
    let trimmed = uri.strip_prefix("spotify:playlist:").unwrap_or(uri);
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

pub async fn run(access_token: &str) -> Result<WebReport> {
    let client = SpotifyClient::new(access_token);
    println!("== Spotify Web API (Dec 2026 Personal tier) ==");

    let profile = client
        .me()
        .await
        .context("GET /me failed even with a fresh access token")?;
    println!(
        "PASS /me -> product={} country={} (account id retained for collection URI)",
        profile.product.as_deref().unwrap_or("unknown"),
        profile.country.as_deref().unwrap_or("unknown")
    );
    let mut failures = Vec::new();

    let mut sample_track_uri = None;
    match client.search_best_match("JACE! Wockhardt", 3).await {
        Ok(response) => {
            let best = response
                .best_match
                .as_ref()
                .and_then(SearchBestMatch::best_uri)
                .or_else(|| {
                    response
                        .tracks
                        .items
                        .first()
                        .and_then(SpotifyTrack::uri_or_id)
                });
            sample_track_uri = best.clone();
            if let Some(uri) = best {
                println!(
                    "PASS /search?best_match=true -> best={} (tracks={})",
                    uri,
                    response.tracks.items.len()
                );
            } else {
                failures.push("/search returned no playable best match".to_string());
                println!("FAIL /search?best_match=true -> no result");
            }
        }
        Err(err) => {
            failures.push(format!("/search: {err}"));
            println!("FAIL /search?best_match=true -> {err}");
        }
    }

    let mut liked_uris = Vec::new();
    let mut library_ok = false;
    match client.library(50, 0).await {
        Ok(page) => {
            liked_uris = page
                .items
                .iter()
                .filter_map(LibraryItem::uri)
                .filter(|uri| uri.starts_with("spotify:track:"))
                .collect();
            println!(
                "PASS /me/library -> items={} total={} liked_track_uris={}",
                page.items.len(),
                page.total,
                liked_uris.len()
            );
            library_ok = true;
        }
        Err(err) => {
            println!("INFO /me/library -> {err} (trying /me/tracks fallback)");
        }
    }
    if !library_ok {
        match client.saved_tracks(50, 0).await {
            Ok(page) => {
                let uris: Vec<String> = page
                    .items
                    .iter()
                    .filter_map(LibraryItem::uri)
                    .filter(|uri| uri.starts_with("spotify:track:"))
                    .collect();
                println!(
                    "PASS /me/tracks fallback -> items={} liked_track_uris={}",
                    page.items.len(),
                    uris.len()
                );
                if !uris.is_empty() {
                    liked_uris = uris;
                } else {
                    failures.push("/me/tracks fallback returned no liked track URIs".to_string());
                }
            }
            Err(err) => {
                failures.push(format!("/me/library and /me/tracks fallback: {err}"));
                println!("FAIL /me/tracks fallback -> {err}");
            }
        }
    }

    let mut playlist_id = match client.me_playlists(1).await {
        Ok(page) => page
            .items
            .first()
            .and_then(playlist_uri_or_id)
            .and_then(|uri| playlist_id_from(&uri)),
        Err(err) => {
            println!("INFO /me/playlists -> {err}");
            None
        }
    };
    if playlist_id.is_none() {
        if let Ok(response) = client.search_best_match("JACE!", 1).await {
            playlist_id = response
                .playlists
                .items
                .first()
                .and_then(playlist_uri_or_id)
                .and_then(|uri| playlist_id_from(&uri));
        }
    }
    if let Some(id) = playlist_id {
        match client.playlist_items(&id, 5, 0).await {
            Ok(page) => println!(
                "PASS /playlists/{id}/items -> items={} total={}",
                page.items.len(),
                page.total
            ),
            Err(err) => {
                failures.push(format!("/playlists/{id}/items: {err}"));
                println!("FAIL /playlists/{id}/items -> {err}");
            }
        }
    } else {
        println!("SKIP /playlists/{{id}}/items (no playlist found for test)");
    }

    match client.recently_played(5).await {
        Ok(page) => println!(
            "PASS /me/player/recently-played -> items={} total={}",
            page.items.len(),
            page.total
        ),
        Err(err) => {
            failures.push(format!("/me/player/recently-played: {err}"));
            println!("FAIL /me/player/recently-played -> {err}");
        }
    }

    Ok(WebReport {
        account_id: profile.id.clone(),
        collection_uri: profile.collection_uri(),
        sample_track_uri,
        liked_uris,
        failures,
    })
}

fn playlist_uri_or_id(playlist: &PlaylistSummary) -> Option<String> {
    playlist.uri_or_id()
}
