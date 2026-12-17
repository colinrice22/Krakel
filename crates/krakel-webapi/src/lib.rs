//! Pure Rust Spotify Web API client for Krakel.
//!
//! No Windows, UI, Soloist, or keyring dependencies live here. Tokens are
//! supplied by the caller (`krakel-daemon` reads them from `krakel-os`).

pub mod auth;
pub mod batch;
pub mod cache;
mod cache_client;
pub mod client;
pub mod endpoints;
pub mod error;
pub mod mutations;
pub mod pkce;
pub mod search;
pub mod types;

pub use auth::{
    build_authorize_url, exchange_code, refresh_access_token, refresh_access_token_with_callback,
    TokenResponse, DEFAULT_REDIRECT_URI, SCOPES,
};
pub use cache::WebCache;
pub use client::{ApiError, SpotifyClient};
pub use error::{AuthError, WebApiError};
pub use pkce::{code_challenge, PkcePair};
pub use search::SearchResponse;
pub use types::{
    ArtistPage, FollowingPage, LibraryItem, Paged, PlayHistoryItem, PlaylistItem, PlaylistSummary,
    SavedAlbum, SimplifiedAlbum, SimplifiedArtist, SpotifyImage, SpotifyProfile, SpotifyTrack,
};
