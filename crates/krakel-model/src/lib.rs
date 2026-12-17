//! Pure Rust unified state model for Krakel.
//!
//! No Windows, UI, Soloist, network, or keyring dependencies live here.

mod clip;
mod command;
mod config;
mod faceplate;
mod ios_sync;
mod mixtape;
mod player;
mod track;
mod types;

pub use clip::{PlayEvent, TrackClip};
pub use command::Command;
pub use config::{AppConfig, FeatureToggles};
pub use faceplate::SkinManifest;
pub use ios_sync::{IosDeviceConfig, IosSyncStatus};
pub use mixtape::{Mixtape, MixtapeItem};
pub use player::{PlaybackContext, PlayerDisallows, PlayerState, QueueState};
pub use track::Track;
pub use types::{AudioSource, FaceplateId, RepeatMode, WindowMode};
