//! Spotify Soloist 2.0 process supervisor and local WebSocket protocol.

pub mod client;
pub mod process;
pub mod protocol;
pub mod session;
pub mod supervisor;
pub mod updater;

pub use client::{SoloistClient, SoloistError, DEFAULT_COMMAND_TIMEOUT};
pub use process::{
    clear_stale_endpoint, read_ws_endpoint, spawn_daemon, store_api_key, validate_loopback_ws_addr,
    SoloistLaunch, WS_ENDPOINT_TIMEOUT, WS_POLL_INTERVAL,
};
pub use protocol::{
    Event, PlaybackOptions, PlaybackState, Position, QueueEntry, QueueSnapshot, SoloistCommand,
};
pub use session::{ExitReport, RunningSoloist, SessionEvent};
pub use supervisor::{
    expiry_warning_days, is_expiry_warning, Backoff, ExitAction, Supervisor, BACKOFF_STEPS,
    EXIT_CODE_EXPIRED, FAULT_BANNER, MAX_RAPID_RETRIES,
};
pub use updater::{
    atomic_swap_executable, sha256_hex, update_soloist, OfficialUpdateHook, UpdateError,
    UpdateHook, UpdateReason, VerifiedRelease, OFFICIAL_RELEASE_URL,
};
