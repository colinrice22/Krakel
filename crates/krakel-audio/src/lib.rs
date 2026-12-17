//! Local playback engine skeleton (rodio/symphonia wiring lands in Milestone 2).

/// Human-readable backend note for status surfaces.
pub const BACKEND_PLACEHOLDER: &str = "local audio engine placeholder";

/// Logical local output request; decoded audio is added later.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalPlaybackRequest {
    pub local_id: String,
    pub path: String,
    pub start_position_ms: u64,
}

impl LocalPlaybackRequest {
    pub fn new(local_id: impl Into<String>, path: impl Into<String>) -> Self {
        Self {
            local_id: local_id.into(),
            path: path.into(),
            start_position_ms: 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constructs_local_request() {
        let request = LocalPlaybackRequest::new("7", "C:/Music/7.mp3");
        assert_eq!(request.local_id, "7");
        assert_eq!(request.start_position_ms, 0);
    }
}
