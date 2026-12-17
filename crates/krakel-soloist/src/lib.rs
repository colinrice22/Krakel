//! Spotify Soloist 2.0 process supervisor and local WebSocket protocol.

pub mod client;
pub mod process;
pub mod protocol;

pub use client::{SoloistClient, SoloistError};
pub use process::{read_ws_endpoint, spawn_daemon, store_api_key, SoloistLaunch};
pub use protocol::{Event, PlaybackOptions, PlaybackState, Position, QueueEntry, SoloistCommand};
