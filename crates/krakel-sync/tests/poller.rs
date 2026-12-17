use std::time::Duration;

use serde_json::json;
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use krakel_sync::{
    JobPoller, JobStatus, KrakelSyncClient, PollerState, SyncJob, FAST_POLL_INTERVAL,
    FAST_POLL_WINDOW, MAX_POLL_DURATION, SLOW_POLL_INTERVAL,
};

fn job(id: &str, status: JobStatus) -> SyncJob {
    SyncJob {
        id: id.to_string(),
        status,
        stage: "processing".to_string(),
        title: None,
        artist: None,
        album: None,
        track_id: None,
        error: None,
        updated_at: "2026-12-17T00:00:00Z".to_string(),
    }
}

#[test]
fn backoff_uses_two_seconds_then_five_seconds_until_five_minutes() {
    assert_eq!(
        JobPoller::poll_interval(Duration::ZERO),
        Some(FAST_POLL_INTERVAL)
    );
    assert_eq!(
        JobPoller::poll_interval(FAST_POLL_WINDOW - Duration::from_millis(1)),
        Some(FAST_POLL_INTERVAL)
    );
    assert_eq!(
        JobPoller::poll_interval(FAST_POLL_WINDOW),
        Some(SLOW_POLL_INTERVAL)
    );
    assert_eq!(
        JobPoller::poll_interval(MAX_POLL_DURATION - Duration::from_secs(1)),
        Some(SLOW_POLL_INTERVAL)
    );
    assert_eq!(JobPoller::poll_interval(MAX_POLL_DURATION), None);
}

#[test]
fn advance_switches_intervals_and_times_out() {
    let mut poller = JobPoller::new("job-1");
    assert_eq!(poller.state(), PollerState::Polling);
    assert_eq!(poller.next_delay(), Some(Duration::from_secs(2)));

    assert_eq!(
        poller.advance(Duration::from_secs(29)),
        Some(Duration::from_secs(2))
    );
    assert_eq!(
        poller.advance(Duration::from_secs(1)),
        Some(Duration::from_secs(5))
    );
    assert_eq!(
        poller.advance(Duration::from_secs(250)),
        Some(Duration::from_secs(5))
    );
    assert_eq!(poller.advance(Duration::from_secs(20)), None);
    assert_eq!(poller.state(), PollerState::TimedOut);
    assert!(poller.state().is_terminal());
}

#[tokio::test]
async fn terminal_job_stops_polling_without_further_requests() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v1/jobs/job-1"))
        .and(header("authorization", "Bearer token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": "job-1",
            "status": "ready",
            "stage": "done",
            "track_id": "42",
            "updated_at": 1700000000
        })))
        .mount(&server)
        .await;

    let client = KrakelSyncClient::new(server.uri(), "token");
    let mut poller = JobPoller::new("job-1");
    let update = poller.poll_once(&client).await.unwrap().unwrap();

    assert_eq!(update.state, PollerState::Ready);
    assert_eq!(update.job.status, JobStatus::Ready);
    assert_eq!(update.next_poll_in, None);
    assert_eq!(poller.poll_count(), 1);
    assert!(poller.poll_once(&client).await.unwrap().is_none());
    assert_eq!(poller.poll_count(), 1);
}

#[test]
fn review_and_failed_are_terminal_states() {
    let mut review = JobPoller::new("job-r");
    let update = review.observe(job("job-r", JobStatus::Review));
    assert_eq!(update.state, PollerState::Review);
    assert_eq!(update.next_poll_in, None);
    assert_eq!(review.next_delay(), None);

    let mut failed = JobPoller::new("job-f");
    let update = failed.observe(job("job-f", JobStatus::Failed));
    assert_eq!(update.state, PollerState::Failed);
    assert_eq!(update.next_poll_in, None);
    assert_eq!(failed.state(), PollerState::Failed);

    let mut queued = JobPoller::new("job-q");
    let update = queued.observe(job("job-q", JobStatus::Queued));
    assert_eq!(update.state, PollerState::Polling);
    assert_eq!(update.next_poll_in, Some(Duration::from_secs(2)));
}

#[tokio::test]
async fn expired_poller_returns_none_without_request() {
    let server = MockServer::start().await;
    let client = KrakelSyncClient::new(server.uri(), "token");
    let mut poller = JobPoller::new("job-old").with_elapsed(MAX_POLL_DURATION);

    assert_eq!(poller.state(), PollerState::TimedOut);
    assert!(poller.poll_once(&client).await.unwrap().is_none());
    assert_eq!(poller.poll_count(), 0);
}

#[tokio::test]
async fn wait_for_terminal_emits_update_and_returns_job() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v1/jobs/job-2"))
        .and(header("authorization", "Bearer token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": "job-2",
            "status": "ready",
            "stage": "done",
            "title": "Aerodynamic",
            "updated_at": "2026-12-17T00:00:00Z"
        })))
        .mount(&server)
        .await;

    let client = KrakelSyncClient::new(server.uri(), "token");
    let mut seen_states = Vec::new();
    let finished = JobPoller::new("job-2")
        .wait_for_terminal(&client, |update| seen_states.push(update.state))
        .await
        .unwrap();

    assert_eq!(seen_states, vec![PollerState::Ready]);
    assert_eq!(finished.id, "job-2");
    assert_eq!(finished.status, JobStatus::Ready);
    assert_eq!(finished.title.as_deref(), Some("Aerodynamic"));
}

#[tokio::test]
async fn wait_for_terminal_returns_timeout_error() {
    let server = MockServer::start().await;
    let client = KrakelSyncClient::new(server.uri(), "token");
    let result = JobPoller::new("job-old")
        .with_elapsed(MAX_POLL_DURATION)
        .wait_for_terminal(&client, |_| {})
        .await;

    assert!(matches!(
        result,
        Err(krakel_sync::PollerError::TimedOut { .. })
    ));
}
