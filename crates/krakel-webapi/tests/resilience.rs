use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use serde_json::json;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use krakel_webapi::auth::refresh_access_token_at_with_callback;
use krakel_webapi::{SpotifyClient, WebApiError, WebCache};

fn client(server: &MockServer, cache: &WebCache) -> SpotifyClient {
    SpotifyClient::new("test-token")
        .with_base_url(server.uri())
        .with_cache(Arc::new(cache.clone()))
        .with_retry_backoff_ms(1)
        .with_quota_cooldown_secs(60)
}

#[tokio::test]
async fn auth_invalid_grant_emits_reauth_and_clears_via_callback() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/token"))
        .respond_with(ResponseTemplate::new(400).set_body_json(json!({"error": "invalid_grant"})))
        .mount(&server)
        .await;

    let cleared = Arc::new(AtomicBool::new(false));
    let flag = cleared.clone();
    let http = reqwest::Client::new();
    let token_url = format!("{}/token", server.uri());
    let result = refresh_access_token_at_with_callback(
        &http,
        &token_url,
        "client-id",
        "refresh-token",
        move || flag.store(true, Ordering::SeqCst),
    )
    .await;
    assert!(matches!(result, Err(WebApiError::ReauthRequired)));
    assert!(cleared.load(Ordering::SeqCst));
}

#[tokio::test]
async fn api_400_invalid_grant_maps_to_reauth_required() {
    let server = MockServer::start().await;
    let cache = WebCache::in_memory().await.unwrap();
    Mock::given(method("GET"))
        .and(path("/me"))
        .respond_with(ResponseTemplate::new(400).set_body_json(json!({"error": "invalid_grant"})))
        .mount(&server)
        .await;

    let err = client(&server, &cache).me().await.unwrap_err();
    assert!(matches!(err, WebApiError::ReauthRequired));
    assert_eq!(
        server.received_requests().await.unwrap_or_default().len(),
        1
    );
}

#[tokio::test]
async fn quota_exceeded_trips_breaker_and_serves_stale_cache() {
    let server = MockServer::start().await;
    let cache = WebCache::in_memory().await.unwrap();
    Mock::given(method("GET"))
        .and(path("/me"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"account_id": "acct-1"})))
        .up_to_n_times(1)
        .mount(&server)
        .await;

    let client = client(&server, &cache);
    assert_eq!(client.me().await.unwrap().id, "acct-1");
    cache.expire("me").await.unwrap();

    Mock::given(method("GET"))
        .and(path("/me"))
        .respond_with(ResponseTemplate::new(429).set_body_json(json!({
            "error": {
                "status": 429,
                "message": "Quota exceeded",
                "reason": "QUOTA_EXCEEDED"
            }
        })))
        .mount(&server)
        .await;
    let stale = client.me().await.unwrap();
    assert_eq!(stale.id, "acct-1");
    assert!(client.quota_breaker_active().await);

    let err = client.search_best_match("jace", 3).await.unwrap_err();
    assert!(matches!(err, WebApiError::QuotaExceeded));
    assert_eq!(
        server.received_requests().await.unwrap_or_default().len(),
        2
    );
}

#[tokio::test]
async fn retries_transient_502_up_to_twice() {
    let server = MockServer::start().await;
    let cache = WebCache::in_memory().await.unwrap();
    Mock::given(method("GET"))
        .and(path("/me"))
        .respond_with(ResponseTemplate::new(502))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/me"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"account_id": "acct-retry"})))
        .mount(&server)
        .await;

    let profile = client(&server, &cache).me().await.unwrap();
    assert_eq!(profile.id, "acct-retry");
    assert_eq!(
        server.received_requests().await.unwrap_or_default().len(),
        2
    );
}

#[tokio::test]
async fn honors_retry_after_on_429_then_succeeds() {
    let server = MockServer::start().await;
    let cache = WebCache::in_memory().await.unwrap();
    Mock::given(method("GET"))
        .and(path("/me"))
        .respond_with(ResponseTemplate::new(429).insert_header("Retry-After", "0"))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/me"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"account_id": "acct-ok"})))
        .mount(&server)
        .await;

    let profile = client(&server, &cache).me().await.unwrap();
    assert_eq!(profile.id, "acct-ok");
    assert_eq!(
        server.received_requests().await.unwrap_or_default().len(),
        2
    );
}

#[tokio::test]
async fn coalesces_identical_inflight_gets() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/me"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_delay(Duration::from_millis(120))
                .set_body_json(json!({"account_id": "acct-shared"})),
        )
        .mount(&server)
        .await;

    let client = SpotifyClient::new("test-token")
        .with_base_url(server.uri())
        .with_retry_backoff_ms(1);
    let first = client.clone();
    let second = client.clone();
    let (left, right) = tokio::join!(first.me(), second.me());
    assert_eq!(left.unwrap().id, "acct-shared");
    assert_eq!(right.unwrap().id, "acct-shared");
    assert_eq!(
        server.received_requests().await.unwrap_or_default().len(),
        1
    );
}
