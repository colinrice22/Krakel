mod command;
mod entity;
mod event;

pub use command::SoloistCommand;
pub use entity::{
    CoverImage, Creator, Decorations, Entity, EntityPlayback, Identity, ParentEntity,
    VisualIdentity,
};
pub use event::{Event, PlaybackOptions, PlaybackState, Position, QueueEntry, QueueSnapshot};

#[derive(Debug, thiserror::Error)]
pub enum ProtocolError {
    #[error("invalid Soloist JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("invalid Soloist event payload: {0}")]
    Payload(String),
}
