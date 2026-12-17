use serde::{Deserialize, Serialize};
use url::Url;

pub const AUTHORIZE_URL: &str = "https://accounts.spotify.com/authorize";
pub const TOKEN_URL: &str = "https://accounts.spotify.com/api/token";
pub const DEFAULT_REDIRECT_URI: &str = "http://127.0.0.1:43821/callback";
pub const SCOPES: &str = "user-read-private user-read-email user-library-read \
user-read-recently-played playlist-read-private playlist-read-collaborative \
playlist-modify-private playlist-modify-public";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenResponse {
    pub access_token: String,
    #[serde(default)]
    pub token_type: String,
    #[serde(default)]
    pub expires_in: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refresh_token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum AuthError {
    #[error("invalid Spotify authorize URL")]
    InvalidUrl,
    #[error("HTTP request failed: {0}")]
    Request(#[from] reqwest::Error),
    #[error("Spotify token endpoint returned {status}: {body}")]
    Status { status: u16, body: String },
    #[error("invalid token JSON: {0}")]
    Decode(#[from] serde_json::Error),
}

pub fn build_authorize_url(
    client_id: &str,
    redirect_uri: &str,
    state: &str,
    code_challenge: &str,
    scopes: &str,
) -> String {
    let mut url = match Url::parse(AUTHORIZE_URL) {
        Ok(url) => url,
        Err(_) => return String::new(),
    };
    url.query_pairs_mut()
        .append_pair("response_type", "code")
        .append_pair("client_id", client_id)
        .append_pair("redirect_uri", redirect_uri)
        .append_pair("code_challenge_method", "S256")
        .append_pair("code_challenge", code_challenge)
        .append_pair("state", state)
        .append_pair("scope", scopes);
    url.to_string()
}

async fn post_token(
    http: &reqwest::Client,
    form: &[(&str, &str)],
) -> Result<TokenResponse, AuthError> {
    let response = http.post(TOKEN_URL).form(form).send().await?;
    let status = response.status();
    let text = response.text().await?;
    if !status.is_success() {
        let body: String = text.chars().take(400).collect();
        return Err(AuthError::Status {
            status: status.as_u16(),
            body,
        });
    }
    Ok(serde_json::from_str(&text)?)
}

pub async fn exchange_code(
    http: &reqwest::Client,
    client_id: &str,
    code: &str,
    redirect_uri: &str,
    code_verifier: &str,
) -> Result<TokenResponse, AuthError> {
    post_token(
        http,
        &[
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", redirect_uri),
            ("client_id", client_id),
            ("code_verifier", code_verifier),
        ],
    )
    .await
}

pub async fn refresh_access_token(
    http: &reqwest::Client,
    client_id: &str,
    refresh_token: &str,
) -> Result<TokenResponse, AuthError> {
    post_token(
        http,
        &[
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh_token),
            ("client_id", client_id),
        ],
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn authorize_url_contains_pkce_parameters() {
        let url = build_authorize_url(
            "client-123",
            DEFAULT_REDIRECT_URI,
            "state-xyz",
            "challenge-abc",
            "user-read-private",
        );
        let parsed = Url::parse(&url).unwrap();
        assert_eq!(parsed.host_str(), Some("accounts.spotify.com"));
        let params: std::collections::HashMap<_, _> = parsed.query_pairs().into_owned().collect();
        assert_eq!(
            params.get("response_type").map(String::as_str),
            Some("code")
        );
        assert_eq!(
            params.get("client_id").map(String::as_str),
            Some("client-123")
        );
        assert_eq!(
            params.get("redirect_uri").map(String::as_str),
            Some("http://127.0.0.1:43821/callback")
        );
        assert_eq!(
            params.get("code_challenge_method").map(String::as_str),
            Some("S256")
        );
        assert_eq!(
            params.get("code_challenge").map(String::as_str),
            Some("challenge-abc")
        );
        assert_eq!(params.get("state").map(String::as_str), Some("state-xyz"));
    }

    #[test]
    fn scopes_cover_library_playlists_and_recent() {
        for scope in [
            "user-library-read",
            "user-read-recently-played",
            "playlist-read-private",
            "playlist-modify-private",
            "playlist-modify-public",
        ] {
            assert!(SCOPES.split_whitespace().any(|item| item == scope));
        }
    }

    #[test]
    fn parses_token_response_without_refresh_token() {
        let response: TokenResponse =
            serde_json::from_str(r#"{"access_token":"a","token_type":"Bearer","expires_in":3600}"#)
                .unwrap();
        assert_eq!(response.access_token, "a");
        assert!(response.refresh_token.is_none());
    }
}
