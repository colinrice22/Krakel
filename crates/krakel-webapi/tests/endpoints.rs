use std::sync::Arc;

use serde_json::json;
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

use krakel_webapi::{SpotifyClient, WebCache};

fn client(server: &MockServer, cache: &WebCache) -> SpotifyClient {
    SpotifyClient::new("test-token")
        .with_base_url(server.uri())
        .with_cache(Arc::new(cache.clone()))
        .with_retry_backoff_ms(1)
        .with_quota_cooldown_secs(60)
}

#[tokio::test]
async fn liked_songs_use_me_tracks_and_apply_optimistic_delta() {
    let server = MockServer::start().await;
    let cache = WebCache::in_memory().await.unwrap();
    Mock::given(method("GET"))
        .and(path("/me/tracks"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "items": [{"added_at": "2026-01-01T00:00:00Z", "track": {"id": "a", "name": "A"}}],
            "total": 1,
            "limit": 50,
            "offset": 0
        })))
        .mount(&server)
        .await;
    Mock::given(method("PUT"))
        .and(path("/me/library"))
        .and(query_param("uris", "spotify:track:c"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;
    Mock::given(method("DELETE"))
        .and(path("/me/library"))
        .and(query_param("uris", "spotify:track:a"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;

    let client = client(&server, &cache);
    let initial = client.liked_songs(50, 0).await.unwrap();
    assert_eq!(initial.items.len(), 1);
    assert_eq!(initial.items[0].uri().as_deref(), Some("spotify:track:a"));

    client.save_library(["spotify:track:c"]).await.unwrap();
    let added = client.liked_songs(50, 0).await.unwrap();
    let uris: Vec<String> = added.items.iter().filter_map(|item| item.uri()).collect();
    assert!(uris.contains(&"spotify:track:a".to_string()));
    assert!(uris.contains(&"spotify:track:c".to_string()));

    client.remove_library(["spotify:track:a"]).await.unwrap();
    let removed = client.liked_songs(50, 0).await.unwrap();
    let uris: Vec<String> = removed.items.iter().filter_map(|item| item.uri()).collect();
    assert!(!uris.contains(&"spotify:track:a".to_string()));
    assert!(uris.contains(&"spotify:track:c".to_string()));

    let gets = server
        .received_requests()
        .await
        .unwrap_or_default()
        .iter()
        .filter(|request| request.url.path() == "/me/tracks")
        .count();
    assert_eq!(gets, 1);
}

#[tokio::test]
async fn saved_pages_recently_played_and_library_contains() {
    let server = MockServer::start().await;
    let cache = WebCache::in_memory().await.unwrap();
    Mock::given(method("GET"))
        .and(path("/me/albums"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "items": [{"added_at": "2026-01-01T00:00:00Z", "album": {
                "id": "al1", "name": "LP", "album_group": "album", "label": "Label"
            }}],
            "total": 1
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/me/following"))
        .and(query_param("type", "artist"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "artists": {"items": [{"id": "ar1", "name": "JACE!", "uri": "spotify:artist:ar1"}], "total": 1}
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/me/player/recently-played"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "items": [{"played_at": "2026-01-01T00:00:00Z", "track": {"id": "t1", "name": "One"}}]
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/me/library/contains"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([true, false])))
        .mount(&server)
        .await;

    let client = client(&server, &cache);
    let albums = client.me_albums(20, 0).await.unwrap();
    assert_eq!(albums.items[0].album.album_group.as_deref(), Some("album"));
    assert_eq!(albums.items[0].album.label.as_deref(), Some("Label"));
    let artists = client.followed_artists(20).await.unwrap();
    assert_eq!(artists.items[0].name, "JACE!");
    let recent = client.recently_played(5).await.unwrap();
    assert_eq!(recent.total, 0);
    assert_eq!(recent.items.len(), 1);
    let contains = client
        .library_contains(["spotify:track:a", "spotify:track:b"])
        .await
        .unwrap();
    assert_eq!(contains, vec![true, false]);
}

#[tokio::test]
async fn batch_hydration_skips_nulls_and_caches_for_a_day() {
    let server = MockServer::start().await;
    let cache = WebCache::in_memory().await.unwrap();
    Mock::given(method("GET"))
        .and(path("/tracks"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "tracks": [null, {"id": "t1", "name": "One"}]
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/albums"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "albums": [{"id": "al1", "name": "LP", "album_group": "single", "label": "Label"}]
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/artists"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "artists": [null, {"id": "ar1", "name": "JACE!"}]
        })))
        .mount(&server)
        .await;

    let client = client(&server, &cache);
    let tracks = client.tracks(["t1", "missing"]).await.unwrap();
    assert_eq!(tracks.len(), 1);
    assert_eq!(tracks[0].name, "One");
    let albums = client.albums(["al1"]).await.unwrap();
    assert_eq!(albums[0].album_group.as_deref(), Some("single"));
    assert_eq!(albums[0].label.as_deref(), Some("Label"));
    let artists = client.artists(["ar1"]).await.unwrap();
    assert_eq!(artists[0].name, "JACE!");

    let _ = client.tracks(["t1", "missing"]).await.unwrap();
    let _ = client.albums(["al1"]).await.unwrap();
    let _ = client.artists(["ar1"]).await.unwrap();
    assert_eq!(
        server.received_requests().await.unwrap_or_default().len(),
        3
    );
}

#[tokio::test]
async fn playlist_mutations_use_items_body_and_reorder() {
    let server = MockServer::start().await;
    let cache = WebCache::in_memory().await.unwrap();
    Mock::given(method("POST"))
        .and(path("/me/playlists"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({"id": "newid", "name": "Fresh", "snapshot_id": "s0"})),
        )
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/playlists/pid/items"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"snapshot_id": "s1"})))
        .mount(&server)
        .await;
    Mock::given(method("DELETE"))
        .and(path("/playlists/pid/items"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"snapshot_id": "s2"})))
        .mount(&server)
        .await;
    Mock::given(method("PUT"))
        .and(path("/playlists/pid/items"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"snapshot_id": "s3"})))
        .mount(&server)
        .await;

    let client = client(&server, &cache);
    let created = client.create_playlist("Fresh").await.unwrap();
    assert_eq!(created.id.as_deref(), Some("newid"));
    let added = client
        .add_playlist_items("spotify:playlist:pid", ["spotify:track:a"])
        .await
        .unwrap();
    assert_eq!(added.as_deref(), Some("s1"));
    let removed = client
        .remove_playlist_items("pid", ["spotify:track:a"])
        .await
        .unwrap();
    assert_eq!(removed.as_deref(), Some("s2"));
    let moved = client
        .reorder_playlist_items("pid", 1, 3, Some(1), Some("s2"))
        .await
        .unwrap();
    assert_eq!(moved.as_deref(), Some("s3"));

    let requests = server.received_requests().await.unwrap_or_default();
    let delete_body = requests
        .iter()
        .find(|request| request.method.as_str() == "DELETE")
        .map(|request| String::from_utf8_lossy(&request.body).to_string())
        .unwrap();
    assert!(delete_body.contains("items"));
    assert!(delete_body.contains("spotify:track:a"));
}

#[tokio::test]
async fn artist_page_combines_albums_and_track_search() {
    let server = MockServer::start().await;
    let cache = WebCache::in_memory().await.unwrap();
    Mock::given(method("GET"))
        .and(path("/artists/ar1/albums"))
        .and(query_param("include_groups", "album,single"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "items": [{"id": "al1", "name": "LP"}],
            "total": 1
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/search"))
        .and(query_param("type", "track"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "tracks": {"items": [{"id": "t1", "name": "Hit"}], "total": 1}
        })))
        .mount(&server)
        .await;

    let client = client(&server, &cache);
    let page = client.artist_page("ar1", "JACE!").await.unwrap();
    assert_eq!(page.albums.len(), 1);
    assert_eq!(page.top_tracks.len(), 1);
    assert_eq!(page.top_tracks[0].name, "Hit");

    let requests = server.received_requests().await.unwrap_or_default();
    let search_request = requests
        .iter()
        .find(|request| request.url.path() == "/search")
        .unwrap();
    let query = search_request.url.query().unwrap_or_default();
    assert!(query.contains("limit=10"));
    assert!(query.contains("artist"));
    assert!(query.contains("JACE"));
}
