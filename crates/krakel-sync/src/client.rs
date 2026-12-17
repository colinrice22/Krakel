//! Authenticated client for the Krakel Sync `/api/v1/*` JSON API.

use std::fmt;
use std::time::Duration;

use reqwest::header::RANGE;
use reqwest::{Client, RequestBuilder, StatusCode};
use serde::de::DeserializeOwned;

use crate::types::{
    FinalizedTrack, JobAccepted, JobRequest, ListEnvelope, SearchCandidate, SearchMode, SyncJob,
    SyncService,
};

pub const API_V1_PREFIX: &str = "/api/v1";
pub const SEARCH_PATH: &str = "/api/v1/search";
pub const JOBS_PATH: &str = "/api/v1/jobs";
pub const TRACKS_PATH: &str = "/api/v1/tracks";

#[derive(Debug, thiserror::Error)]
pub enum SyncApiError {
    #[error("HTTP request failed: {0}")]
    Request(#[from] reqwest::Error),
    #[error("Krakel Sync rejected credentials (401) for {path}")]
    Unauthorized { path: String },
    #[error("Krakel Sync returned {status} for {path}: {body}")]
    Status {
        status: u16,
        path: String,
        body: String,
    },
    #[error("invalid JSON from {path}: {source}")]
    Decode {
        path: String,
        source: serde_json::Error,
    },
}

impl SyncApiError {
    pub fn status(&self) -> Option<u16> {
        match self {
            Self::Unauthorized { .. } => Some(401),
            Self::Status { status, .. } => Some(*status),
            _ => None,
        }
    }

    pub fn is_unauthorized(&self) -> bool {
        matches!(self, Self::Unauthorized { .. })
    }
}

fn truncate(body: &str, max_chars: usize) -> String {
    body.chars().take(max_chars).collect()
}

fn encode_segment(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

#[derive(Clone)]
pub struct KrakelSyncClient {
    http: Client,
    base_url: String,
    token: String,
}

impl fmt::Debug for KrakelSyncClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("KrakelSyncClient")
            .field("base_url", &self.base_url)
            .field("token", &"<redacted>")
            .finish()
    }
}

impl KrakelSyncClient {
    pub fn new(base_url: impl Into<String>, token: impl Into<String>) -> Self {
        Self {
            http: Client::builder()
                .timeout(Duration::from_secs(30))
                .build()
                .unwrap_or_else(|_| Client::new()),
            base_url: base_url.into().trim_end_matches('/').to_string(),
            token: token.into(),
        }
    }

    pub fn with_http(mut self, http: Client) -> Self {
        self.http = http;
        self
    }

    pub fn set_token(&mut self, token: impl Into<String>) {
        self.token = token.into();
    }

    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// Attach the bearer token to a caller-built request (e.g. stream readers).
    pub fn authorize(&self, builder: RequestBuilder) -> RequestBuilder {
        builder.bearer_auth(&self.token)
    }

    pub fn artwork_url(&self, track_id: &str) -> String {
        format!(
            "{}{}/tracks/{}/artwork",
            self.base_url,
            API_V1_PREFIX,
            encode_segment(track_id)
        )
    }

    pub fn audio_url(&self, track_id: &str) -> String {
        format!(
            "{}{}/tracks/{}/audio",
            self.base_url,
            API_V1_PREFIX,
            encode_segment(track_id)
        )
    }

    /// Authenticated artwork request.
    pub fn artwork_request(&self, track_id: &str) -> RequestBuilder {
        self.authorize(self.http.get(self.artwork_url(track_id)))
    }

    /// Authenticated audio stream request starting at byte 0.
    pub fn audio_request(&self, track_id: &str) -> RequestBuilder {
        self.audio_range_request(track_id, "bytes=0-")
    }

    /// Authenticated audio stream request with an explicit HTTP Range value.
    pub fn audio_range_request(&self, track_id: &str, range: &str) -> RequestBuilder {
        self.authorize(self.http.get(self.audio_url(track_id)))
            .header(RANGE, range)
    }

    fn url(&self, path: &str) -> String {
        format!("{}{}", self.base_url, path)
    }

    fn get(&self, path: &str) -> RequestBuilder {
        self.authorize(self.http.get(self.url(path)))
            .header("Accept", "application/json")
    }

    fn post(&self, path: &str) -> RequestBuilder {
        self.authorize(self.http.post(self.url(path)))
            .header("Accept", "application/json")
    }

    fn job_path(&self, id: &str, suffix: &str) -> String {
        format!("{}/jobs/{}{}", API_V1_PREFIX, encode_segment(id), suffix)
    }

    async fn send_text(&self, builder: RequestBuilder, path: &str) -> Result<String, SyncApiError> {
        let response = builder.send().await?;
        let status = response.status();
        let text = response.text().await?;
        if status == StatusCode::UNAUTHORIZED {
            return Err(SyncApiError::Unauthorized {
                path: path.to_string(),
            });
        }
        if !status.is_success() {
            return Err(SyncApiError::Status {
                status: status.as_u16(),
                path: path.to_string(),
                body: truncate(&text, 400),
            });
        }
        Ok(text)
    }

    async fn send_json<T: DeserializeOwned>(
        &self,
        builder: RequestBuilder,
        path: &str,
    ) -> Result<T, SyncApiError> {
        let text = self.send_text(builder, path).await?;
        serde_json::from_str(&text).map_err(|source| SyncApiError::Decode {
            path: path.to_string(),
            source,
        })
    }

    async fn send_list<T: DeserializeOwned>(
        &self,
        builder: RequestBuilder,
        path: &str,
    ) -> Result<Vec<T>, SyncApiError> {
        let envelope: ListEnvelope<T> = self.send_json(builder, path).await?;
        Ok(envelope.into_vec())
    }

    pub async fn search(
        &self,
        query: &str,
        mode: SearchMode,
        service: SyncService,
    ) -> Result<Vec<SearchCandidate>, SyncApiError> {
        let query_params = [
            ("q", query.to_string()),
            ("mode", mode.as_str().to_string()),
            ("service", service.as_str().to_string()),
        ];
        let builder = self.get(SEARCH_PATH).query(&query_params);
        self.send_list(builder, SEARCH_PATH).await
    }

    pub async fn queue_job(&self, request: &JobRequest) -> Result<JobAccepted, SyncApiError> {
        let builder = self.post(JOBS_PATH).json(request);
        self.send_json(builder, JOBS_PATH).await
    }

    pub async fn list_jobs(&self) -> Result<Vec<SyncJob>, SyncApiError> {
        let builder = self.get(JOBS_PATH);
        self.send_list(builder, JOBS_PATH).await
    }

    pub async fn get_job(&self, id: &str) -> Result<SyncJob, SyncApiError> {
        let path = self.job_path(id, "");
        let builder = self.get(&path);
        self.send_json(builder, &path).await
    }

    pub async fn approve_job(&self, id: &str) -> Result<(), SyncApiError> {
        let path = self.job_path(id, "/approve");
        let builder = self.post(&path);
        self.send_text(builder, &path).await.map(|_| ())
    }

    pub async fn reject_job(&self, id: &str) -> Result<(), SyncApiError> {
        let path = self.job_path(id, "/reject");
        let builder = self.post(&path);
        self.send_text(builder, &path).await.map(|_| ())
    }

    pub async fn list_tracks(
        &self,
        query: &str,
        limit: u32,
        offset: u32,
    ) -> Result<Vec<FinalizedTrack>, SyncApiError> {
        let query_params = [
            ("q", query.to_string()),
            ("limit", limit.to_string()),
            ("offset", offset.to_string()),
        ];
        let builder = self.get(TRACKS_PATH).query(&query_params);
        self.send_list(builder, TRACKS_PATH).await
    }
}
