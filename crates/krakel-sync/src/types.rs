//! Typed JSON contract for the Krakel Sync (SpotiSync) `/api/v1/*` API.

use serde::de::{self, Deserializer, Visitor};
use serde::{Deserialize, Serialize};

fn string_or_number<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    struct Stringish;
    impl<'de> Visitor<'de> for Stringish {
        type Value = String;

        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("a string or number")
        }

        fn visit_str<E: de::Error>(self, value: &str) -> Result<String, E> {
            Ok(value.to_owned())
        }

        fn visit_string<E: de::Error>(self, value: String) -> Result<String, E> {
            Ok(value)
        }

        fn visit_u64<E: de::Error>(self, value: u64) -> Result<String, E> {
            Ok(value.to_string())
        }

        fn visit_i64<E: de::Error>(self, value: i64) -> Result<String, E> {
            Ok(value.to_string())
        }

        fn visit_f64<E: de::Error>(self, value: f64) -> Result<String, E> {
            Ok(value.to_string())
        }

        fn visit_unit<E: de::Error>(self) -> Result<String, E> {
            Ok(String::new())
        }

        fn visit_none<E: de::Error>(self) -> Result<String, E> {
            Ok(String::new())
        }
    }
    deserializer.deserialize_any(Stringish)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchMode {
    Song,
    Album,
    Artist,
}

impl SearchMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Song => "song",
            Self::Album => "album",
            Self::Artist => "artist",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SyncService {
    Soundcloud,
    Youtube,
    Both,
    #[serde(other)]
    Unknown,
}

impl SyncService {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Soundcloud => "soundcloud",
            Self::Youtube => "youtube",
            Self::Both | Self::Unknown => "both",
        }
    }
}

impl Serialize for SyncService {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobStatus {
    Queued,
    Searching,
    Downloading,
    Processing,
    Review,
    Ready,
    Failed,
    Rejected,
    #[serde(other)]
    Unknown,
}

impl JobStatus {
    pub fn is_terminal(self) -> bool {
        matches!(
            self,
            Self::Ready | Self::Review | Self::Failed | Self::Rejected
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchCandidate {
    #[serde(deserialize_with = "string_or_number")]
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub artist: String,
    #[serde(default)]
    pub uploader: String,
    #[serde(default)]
    pub duration_secs: u64,
    #[serde(default)]
    pub source_url: String,
    #[serde(default)]
    pub thumbnail_url: Option<String>,
    #[serde(default = "default_service")]
    pub service: SyncService,
    #[serde(default)]
    pub is_album: bool,
}

fn default_service() -> SyncService {
    SyncService::Unknown
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobRequest {
    pub input: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode: Option<SearchMode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub service: Option<SyncService>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_approve: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub album_mode: Option<bool>,
}

impl JobRequest {
    pub fn new(input: impl Into<String>) -> Self {
        Self {
            input: input.into(),
            source_url: None,
            mode: None,
            service: None,
            auto_approve: None,
            album_mode: None,
        }
    }

    pub fn with_source_url(mut self, source_url: impl Into<String>) -> Self {
        self.source_url = Some(source_url.into());
        self
    }

    pub fn with_mode(mut self, mode: SearchMode) -> Self {
        self.mode = Some(mode);
        self
    }

    pub fn with_service(mut self, service: SyncService) -> Self {
        self.service = Some(service);
        self
    }

    pub fn with_auto_approve(mut self, auto_approve: bool) -> Self {
        self.auto_approve = Some(auto_approve);
        self
    }

    pub fn with_album_mode(mut self, album_mode: bool) -> Self {
        self.album_mode = Some(album_mode);
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobAccepted {
    #[serde(deserialize_with = "string_or_number")]
    pub id: String,
    pub status: JobStatus,
    #[serde(default)]
    pub review_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncJob {
    #[serde(deserialize_with = "string_or_number")]
    pub id: String,
    pub status: JobStatus,
    #[serde(default)]
    pub stage: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub artist: Option<String>,
    #[serde(default)]
    pub album: Option<String>,
    #[serde(default)]
    pub track_id: Option<String>,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default, deserialize_with = "string_or_number")]
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FinalizedTrack {
    #[serde(deserialize_with = "string_or_number")]
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub artist: String,
    #[serde(default)]
    pub album: Option<String>,
    #[serde(default)]
    pub album_artist: Option<String>,
    #[serde(default)]
    pub track_number: Option<u32>,
    #[serde(default)]
    pub disc_number: Option<u32>,
    #[serde(default)]
    pub year: Option<u32>,
    #[serde(default)]
    pub duration_secs: u64,
    #[serde(default)]
    pub relative_path: String,
    #[serde(default, deserialize_with = "string_or_number")]
    pub updated_at: String,
    #[serde(default)]
    pub artwork_url: Option<String>,
    #[serde(default)]
    pub audio_url: Option<String>,
}

/// Accepts either a bare JSON list or a common list envelope.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub(crate) enum ListEnvelope<T> {
    List(Vec<T>),
    Items { items: Vec<T> },
    Jobs { jobs: Vec<T> },
    Tracks { tracks: Vec<T> },
    Results { results: Vec<T> },
    Candidates { candidates: Vec<T> },
    Data { data: Vec<T> },
}

impl<T> ListEnvelope<T> {
    pub(crate) fn into_vec(self) -> Vec<T> {
        match self {
            Self::List(items) => items,
            Self::Items { items } => items,
            Self::Jobs { jobs } => jobs,
            Self::Tracks { tracks } => tracks,
            Self::Results { results } => results,
            Self::Candidates { candidates } => candidates,
            Self::Data { data } => data,
        }
    }
}
