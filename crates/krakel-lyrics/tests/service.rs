use krakel_lyrics::{LyricsCache, LyricsQuery, LyricsService};
use serde_json::json;
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn query() -> LyricsQuery {
    LyricsQuery::new("Song", "Artist")
        .with_album("Album")
        .with_duration_ms(201_000)
}

async fn mount_lrclib_miss(server: &MockServer) {
    Mock::given(method("GET"))
        .and(path("/api/get"))
        .respond_with(ResponseTemplate::new(404))
        .mount(server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/search"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([])))
        .mount(server)
        .await;
}

#[tokio::test]
async fn lrclib_exact_hit_is_cached() {
    let lrclib = MockServer::start().await;
    let netease = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/get"))
        .and(query_param("track_name", "Song"))
        .and(query_param("artist_name", "Artist"))
        .and(query_param("album_name", "Album"))
        .and(query_param("duration", "201"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "trackName": "Song",
            "artistName": "Artist",
            "duration": 201,
            "syncedLyrics": "[00:01.00]Hello\n[00:03.00]World"
        })))
        .expect(1)
        .mount(&lrclib)
        .await;

    let cache = LyricsCache::in_memory().await.unwrap();
    let service = LyricsService::new()
        .with_cache(cache)
        .with_lrclib_base_url(lrclib.uri())
        .with_netease_base_url(netease.uri());

    let first = service.get(&query()).await;
    assert!(first.found);
    assert!(first.synced);
    assert_eq!(first.source.as_deref(), Some("lrclib"));
    assert_eq!(first.lines.len(), 2);
    assert_eq!(
        first.line_at(2_000).map(|line| line.text.as_str()),
        Some("Hello")
    );

    let second = service.get(&query()).await;
    assert_eq!(second, first);
    assert!(netease.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn falls_back_to_netease_when_lrclib_misses() {
    let lrclib = MockServer::start().await;
    mount_lrclib_miss(&lrclib).await;
    let netease = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/search/get"))
        .and(query_param("s", "Artist Song"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "result": {
                "songs": [
                    {"id": 1, "name": "Wrong Song", "artists": [{"name": "Nobody"}], "duration": 50000},
                    {"id": 2, "name": "Song", "artists": [{"name": "Artist"}], "duration": 201000}
                ]
            }
        })))
        .expect(1)
        .mount(&netease)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/song/lyric"))
        .and(query_param("id", "2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "lrc": {"lyric": "[00:01.00]来自网易"}
        })))
        .expect(1)
        .mount(&netease)
        .await;

    let service = LyricsService::new()
        .with_lrclib_base_url(lrclib.uri())
        .with_netease_base_url(netease.uri());
    let result = service.get(&query()).await;
    assert!(result.found);
    assert!(result.synced);
    assert_eq!(result.source.as_deref(), Some("netease"));
    assert_eq!(result.lines[0].text, "来自网易");
}

#[tokio::test]
async fn lrclib_search_uses_scoring_and_word_sync() {
    let lrclib = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/get"))
        .respond_with(ResponseTemplate::new(404))
        .mount(&lrclib)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/search"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([
            {
                "trackName": "Different",
                "artistName": "Someone",
                "duration": 201,
                "syncedLyrics": "[00:01.00]Bad match"
            },
            {
                "trackName": "Song",
                "artistName": "Artist",
                "duration": 201,
                "hasWordSync": true,
                "lyricsfile": "lines:\n- text: Hi\n  start_ms: 1000\n  words:\n    - text: Hi\n      start_ms: 1000\n"
            }
        ])))
        .expect(1)
        .mount(&lrclib)
        .await;

    let service = LyricsService::new().with_lrclib_base_url(lrclib.uri());
    let result = service.get(&query()).await;
    assert_eq!(result.source.as_deref(), Some("lrclib"));
    assert_eq!(result.lines[0].text, "Hi");
    assert_eq!(
        result.word_at(1_200).map(|word| word.text.as_str()),
        Some("Hi")
    );
}

#[tokio::test]
async fn negative_result_is_cached_to_avoid_hammering_apis() {
    let lrclib = MockServer::start().await;
    mount_lrclib_miss(&lrclib).await;
    let netease = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/search/get"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"result": {"songs": []}})))
        .expect(1)
        .mount(&netease)
        .await;

    let cache = LyricsCache::in_memory().await.unwrap();
    let service = LyricsService::new()
        .with_cache(cache)
        .with_lrclib_base_url(lrclib.uri())
        .with_netease_base_url(netease.uri());

    let first = service.get(&query()).await;
    assert!(!first.found);
    let second = service.get(&query()).await;
    assert!(!second.found);

    assert_eq!(lrclib.received_requests().await.unwrap().len(), 2);
    assert_eq!(netease.received_requests().await.unwrap().len(), 1);

    let empty_title = service.get(&LyricsQuery::new("   ", "Artist")).await;
    assert!(!empty_title.found);
}
