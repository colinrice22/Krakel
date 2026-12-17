use serde_json::json;
use wiremock::matchers::{body_json, header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

use krakel_sync::{JobRequest, JobStatus, KrakelSyncClient, SearchMode, SyncApiError, SyncService};

const TOKEN: &str = "test-device-token";

fn client_for(server: &MockServer) -> KrakelSyncClient {
    KrakelSyncClient::new(server.uri(), TOKEN)
}

#[tokio::test]
async fn search_injects_auth_header_and_decodes_candidates() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v1/search"))
        .and(header("authorization", "Bearer test-device-token"))
        .and(query_param("q", "daft punk"))
        .and(query_param("mode", "song"))
        .and(query_param("service", "both"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([
            {
                "id": 12,
                "title": "One More Time",
                "artist": "Daft Punk",
                "uploader": "Daft Punk",
                "duration_secs": 320,
                "source_url": "https://example.test/watch?v=abc",
                "thumbnail_url": "https://example.test/thumb.jpg",
                "service": "youtube",
                "is_album": false
            }
        ])))
        .mount(&server)
        .await;

    let client = client_for(&server);
    let results = client
        .search("daft punk", SearchMode::Song, SyncService::Both)
        .await
        .unwrap();

    assert_eq!(results.len(), 1);
    let hit = &results[0];
    assert_eq!(hit.id, "12");
    assert_eq!(hit.title, "One More Time");
    assert_eq!(hit.artist, "Daft Punk");
    assert_eq!(hit.duration_secs, 320);
    assert_eq!(hit.service, SyncService::Youtube);
    assert!(!hit.is_album);
}

#[tokio::test]
async fn unauthorized_response_maps_to_401_error() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v1/jobs"))
        .respond_with(ResponseTemplate::new(401).set_body_string("invalid device token"))
        .mount(&server)
        .await;

    let client = client_for(&server);
    let error = client.list_jobs().await.unwrap_err();

    assert!(matches!(error, SyncApiError::Unauthorized { .. }));
    assert!(error.is_unauthorized());
    assert_eq!(error.status(), Some(401));
    assert!(!error.to_string().contains(TOKEN));
}

#[tokio::test]
async fn queue_job_posts_typed_payload() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/v1/jobs"))
        .and(header("authorization", "Bearer test-device-token"))
        .and(body_json(json!({
            "input": "Discovery",
            "source_url": "https://example.test/album",
            "mode": "album",
            "service": "youtube",
            "auto_approve": true,
            "album_mode": true
        })))
        .respond_with(ResponseTemplate::new(202).set_body_json(json!({
            "id": "job-7",
            "status": "review",
            "review_url": "/review/job-7"
        })))
        .mount(&server)
        .await;

    let request = JobRequest::new("Discovery")
        .with_source_url("https://example.test/album")
        .with_mode(SearchMode::Album)
        .with_service(SyncService::Youtube)
        .with_auto_approve(true)
        .with_album_mode(true);
    let accepted = client_for(&server).queue_job(&request).await.unwrap();

    assert_eq!(accepted.id, "job-7");
    assert_eq!(accepted.status, JobStatus::Review);
    assert_eq!(accepted.review_url.as_deref(), Some("/review/job-7"));
}

#[tokio::test]
async fn list_get_and_review_jobs_use_bearer_auth() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v1/jobs"))
        .and(header("authorization", "Bearer test-device-token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "jobs": [{
                "id": 9,
                "status": "processing",
                "stage": "downloading",
                "title": "Aerodynamic",
                "artist": "Daft Punk",
                "album": "Discovery",
                "track_id": null,
                "error": null,
                "updated_at": 1700000000
            }]
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/v1/jobs/9"))
        .and(header("authorization", "Bearer test-device-token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": 9,
            "status": "ready",
            "stage": "done",
            "title": "Aerodynamic",
            "artist": "Daft Punk",
            "album": "Discovery",
            "track_id": "42",
            "updated_at": "2026-12-17T00:00:00Z"
        })))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/api/v1/jobs/9/approve"))
        .and(header("authorization", "Bearer test-device-token"))
        .respond_with(ResponseTemplate::new(204))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/api/v1/jobs/9/reject"))
        .and(header("authorization", "Bearer test-device-token"))
        .respond_with(ResponseTemplate::new(204))
        .mount(&server)
        .await;

    let client = client_for(&server);
    let jobs = client.list_jobs().await.unwrap();
    assert_eq!(jobs.len(), 1);
    assert_eq!(jobs[0].id, "9");
    assert_eq!(jobs[0].status, JobStatus::Processing);
    assert_eq!(jobs[0].stage, "downloading");
    assert_eq!(jobs[0].updated_at, "1700000000");

    let job = client.get_job("9").await.unwrap();
    assert_eq!(job.status, JobStatus::Ready);
    assert_eq!(job.track_id.as_deref(), Some("42"));

    client.approve_job("9").await.unwrap();
    client.reject_job("9").await.unwrap();
}

#[tokio::test]
async fn list_tracks_filters_and_builds_stream_helpers() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v1/tracks"))
        .and(header("authorization", "Bearer test-device-token"))
        .and(query_param("q", "daft"))
        .and(query_param("limit", "25"))
        .and(query_param("offset", "5"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "tracks": [{
                "id": 42,
                "title": "Digital Love",
                "artist": "Daft Punk",
                "album": "Discovery",
                "album_artist": "Daft Punk",
                "track_number": 4,
                "disc_number": 1,
                "year": 2001,
                "duration_secs": 301,
                "relative_path": "Daft Punk/Discovery/04 Digital Love.mp3",
                "updated_at": "2026-12-17T00:00:00Z",
                "artwork_url": "/api/v1/tracks/42/artwork",
                "audio_url": "/api/v1/tracks/42/audio"
            }]
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/v1/tracks/42/audio"))
        .and(header("authorization", "Bearer test-device-token"))
        .and(header("range", "bytes=0-99"))
        .respond_with(ResponseTemplate::new(206).set_body_bytes(b"partial"))
        .mount(&server)
        .await;

    let client = client_for(&server);
    let tracks = client.list_tracks("daft", 25, 5).await.unwrap();
    assert_eq!(tracks.len(), 1);
    let track = &tracks[0];
    assert_eq!(track.id, "42");
    assert_eq!(track.title, "Digital Love");
    assert_eq!(track.album_artist.as_deref(), Some("Daft Punk"));
    assert_eq!(track.track_number, Some(4));
    assert_eq!(track.year, Some(2001));
    assert_eq!(
        track.relative_path,
        "Daft Punk/Discovery/04 Digital Love.mp3"
    );

    assert_eq!(
        client.artwork_url("42"),
        format!("{}/api/v1/tracks/42/artwork", server.uri())
    );
    assert_eq!(
        client.audio_url("a b"),
        format!("{}/api/v1/tracks/a%20b/audio", server.uri())
    );

    let response = client
        .audio_range_request("42", "bytes=0-99")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status().as_u16(), 206);
    assert_eq!(response.bytes().await.unwrap().as_ref(), b"partial");
}
