use serde_json::Value;

#[derive(Debug, thiserror::Error)]
pub enum WebApiError {
    #[error("HTTP request failed: {0}")]
    Request(#[from] reqwest::Error),
    #[error("HTTP transport failed: {0}")]
    Transport(String),
    #[error("Spotify returned {status} for {path}: {body}")]
    Status {
        status: u16,
        path: String,
        body: String,
    },
    #[error("invalid JSON from {path}: {source}")]
    Decode {
        path: String,
        source: serde_json::Error,
    },
    #[error("Spotify authorization expired; re-authentication required")]
    ReauthRequired,
    #[error("Spotify quota exceeded; serving cached data")]
    QuotaExceeded,
    #[error("web cache error: {0}")]
    Cache(String),
}

impl WebApiError {
    pub fn is_reauth(&self) -> bool {
        matches!(self, Self::ReauthRequired)
    }

    pub fn is_quota(&self) -> bool {
        matches!(self, Self::QuotaExceeded)
    }

    pub fn from_body(status: u16, path: &str, body: &str) -> Self {
        let trimmed: String = body.chars().take(400).collect();
        if status == 400 && is_invalid_grant(body) {
            return Self::ReauthRequired;
        }
        Self::Status {
            status,
            path: path.to_string(),
            body: trimmed,
        }
    }
}

pub type ApiError = WebApiError;
pub type AuthError = WebApiError;

/// True when a JSON error body reports `{"error": "invalid_grant"}`.
pub fn is_invalid_grant(body: &str) -> bool {
    serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|value| {
            value
                .get("error")
                .and_then(Value::as_str)
                .map(str::to_string)
        })
        .as_deref()
        == Some("invalid_grant")
}

/// True when a JSON error body carries `reason: "QUOTA_EXCEEDED"`.
pub fn is_quota_exceeded(body: &str) -> bool {
    let Ok(value) = serde_json::from_str::<Value>(body) else {
        return false;
    };
    if value.get("reason").and_then(Value::as_str) == Some("QUOTA_EXCEEDED") {
        return true;
    }
    value
        .get("error")
        .and_then(|error| error.get("reason"))
        .and_then(Value::as_str)
        == Some("QUOTA_EXCEEDED")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_invalid_grant_and_quota_reason() {
        assert!(is_invalid_grant(r#"{"error":"invalid_grant"}"#));
        assert!(!is_invalid_grant(r#"{"error":"invalid_token"}"#));
        assert!(is_quota_exceeded(r#"{"reason":"QUOTA_EXCEEDED"}"#));
        assert!(is_quota_exceeded(
            r#"{"error":{"status":429,"message":"quota","reason":"QUOTA_EXCEEDED"}}"#
        ));
        assert!(!is_quota_exceeded(r#"{"error":"rate limited"}"#));
    }

    #[test]
    fn status_400_invalid_grant_maps_to_reauth() {
        let err = WebApiError::from_body(400, "/me", r#"{"error":"invalid_grant"}"#);
        assert!(matches!(err, WebApiError::ReauthRequired));
    }
}
