use thiserror::Error;

/// Errors returned by the local index store, scanner, and watcher.
#[derive(Debug, Error)]
pub enum IndexError {
    #[error("sqlite error: {0}")]
    Sqlite(#[from] sqlx::Error),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("watcher error: {0}")]
    Notify(#[from] notify::Error),
    #[error("metadata error: {0}")]
    Lofty(#[from] lofty::error::LoftyError),
    #[error("{0}")]
    Message(String),
}

pub type Result<T> = std::result::Result<T, IndexError>;
