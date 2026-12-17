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

async fn request_count(server: &MockServer) -> usize {
    server.received_requests().await.unwrap_or_default().len()
}

async fn path_count(server: &MockServer, expected: &str) -> usize {
    server
        .received_requests()
        .await
        .unwrap_or_default()
        .iter()
        .filter(|request| request.url.path() == expected)
        .count()
}

#[tokio::test]
async fn me_cache_hit_reads_sqlite_without_second_request() {
    let server = MockServer::start().await;
    let cache = WebCache::in_memory().await.unwrap();
    Mock::given(method("GET"))
        .and(path("/me"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "account_id": "acct-1",
            "id": "legacy-id"
        })))
        .mount(&server)
        .await;

    let client = client(&server, &cache);
    let first = client.me().await.unwrap();
    let second = client.me().await.unwrap();
    assert_eq!(first.id, "acct-1");
    assert_eq!(second.id, "acct-1");
    assert!(first.product.is_none());
    assert_eq!(request_count(&server).await, 1);
}

#[tokio::test]
async fn search_skips_null_playlist_items_and_uses_best_match() {
    let server = MockServer::start().await;
    let cache = WebCache::in_memory().await.unwrap();
    Mock::given(method("GET"))
        .and(path("/search"))
        .and(query_param("best_match", "true"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "best_match": {"items": [{"uri": "spotify:track:best"}]},
            "tracks": {"items": [{"id": "t1", "name": "One"}], "total": 1},
            "playlists": {
                "items": [null, {"id": "p1", "name": "Mix"}],
                "total": 2
            }
        })))
        .mount(&server)
        .await;

    let client = client(&server, &cache);
    let response = client.search_best_match("jace", 3).await.unwrap();
    assert_eq!(
        response.best_match.as_ref().unwrap().best_uri().as_deref(),
        Some("spotify:track:best")
    );
    assert_eq!(response.tracks.items.len(), 1);
    assert_eq!(response.playlists.items.len(), 1);
    assert_eq!(response.playlists.items[0].id.as_deref(), Some("p1"));
    let _ = client.search_best_match("jace", 3).await.unwrap();
    assert_eq!(request_count(&server).await, 1);
}

#[tokio::test]
async fn playlist_items_use_items_path_and_validate_snapshot() {
    let server = MockServer::start().await;
    let cache = WebCache::in_memory().await.unwrap();
    Mock::given(method("GET"))
        .and(path("/playlists/pid/items"))
        .and(query_param("limit", "2"))
        .and(query_param("offset", "0"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "items": [{"added_at": "2026-01-01T00:00:00Z", "item": {"id": "t1", "name": "One"}}],
            "total": 1,
            "limit": 2,
            "offset": 0,
            "snapshot_id": "s1"
        })))
        .up_to_n_times(1)
        .mount(&server)
        .await;

    let client = client(&server, &cache);
    let page = client
        .playlist_items("spotify:playlist:pid", 2, 0)
        .await
        .unwrap();
    assert_eq!(page.items[0].best_track().unwrap().name, "One");
    assert_eq!(path_count(&server, "/playlists/pid/items").await, 1);

    cache.expire("playlist_items:pid:2:0").await.unwrap();
    Mock::given(method("GET"))
        .and(path("/playlists/pid"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": "pid",
            "name": "Mix",
            "snapshot_id": "s1"
        })))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    let same = client.playlist_items("pid", 2, 0).await.unwrap();
    assert_eq!(same.items[0].best_track().unwrap().name, "One");
    assert_eq!(path_count(&server, "/playlists/pid/items").await, 1);

    cache.expire("playlist_items:pid:2:0").await.unwrap();
    Mock::given(method("GET"))
        .and(path("/playlists/pid"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": "pid",
            "name": "Mix",
            "snapshot_id": "s2"
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/playlists/pid/items"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "items": [{"added_at": "2026-01-02T00:00:00Z", "item": {"id": "t2", "name": "Two"}}],
            "total": 1,
            "limit": 2,
            "offset": 0,
            "snapshot_id": "s2"
        })))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    let changed = client.playlist_items("pid", 2, 0).await.unwrap();
    assert_eq!(changed.items[0].best_track().unwrap().name, "Two");
    assert_eq!(path_count(&server, "/playlists/pid/items").await, 2);
    assert_eq!(path_count(&server, "/playlists/pid").await, 2);
}
