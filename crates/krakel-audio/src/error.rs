use std::io;

/// Errors returned by the local audio engine and its helpers.
#[derive(Debug, thiserror::Error)]
pub enum AudioError {
    #[error("audio output unavailable: {0}")]
    OutputUnavailable(String),
    #[error("no active track")]
    NoActiveTrack,
    #[error("current track has finished")]
    Finished,
    #[error("unsupported media: {0}")]
    Unsupported(String),
    #[error("decode error: {0}")]
    Decode(String),
    #[error("invalid request: {0}")]
    InvalidRequest(String),
    #[error("HTTP status {0}")]
    HttpStatus(u16),
    #[error("io error: {0}")]
    Io(#[from] io::Error),
}
