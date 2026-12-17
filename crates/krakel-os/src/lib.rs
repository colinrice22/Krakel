//! Krakel OS integration: keyring secrets, app paths, locked identities,
//! Discord Rich Presence, SMTC, tray, toasts, hotkeys, and Windows audio
//! utilities (WASAPI loopback, auto-duck, per-device volume).

pub mod auto_duck;
pub mod device_volume;
pub mod discord;
pub mod hotkeys;
pub mod identity;
pub mod paths;
pub mod presence;
pub mod secrets;
pub mod shell;
pub mod smtc;
pub mod toast;
pub mod tray;
pub mod wasapi;

pub use auto_duck::{AutoDuckController, DuckAction, DuckConfig, DuckPhase, DuckStatus};
pub use device_volume::{DeviceVolumeMemory, EndpointChange};
pub use wasapi::{
    LoopbackBackend, LoopbackBackendFactory, LoopbackController, LoopbackError, LoopbackInputs,
    LoopbackMode, MeterFrame,
};
