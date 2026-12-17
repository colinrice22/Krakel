//! Pure Rust Spotify Web API client for Krakel.
//!
//! No Windows, UI, Soloist, or keyring dependencies live here. Tokens are
//! supplied by the caller (`krakel-daemon` reads them from `krakel-os`).

pub mod auth;
pub mod client;
pub mod pkce;
pub mod search;
pub mod types;

pub use auth::{build_authorize_url, exchange_code, refresh_access_token, TokenResponse, SCOPES};
pub use client::{ApiError, SpotifyClient};
pub use pkce::{code_challenge, PkcePair};
pub use types::{
    LibraryItem, Paged, PlayHistoryItem, PlaylistItem, PlaylistSummary, SearchResponse,
    SpotifyProfile, SpotifyTrack,
};
