//! Krakel Desk S7 bridge skeleton (HTTP/WS server on `127.0.0.1:8787` in Milestone 2).

/// Loopback bind address for `adb reverse tcp:8787 tcp:8787`.
pub const DESK_BIND_ADDR: &str = "127.0.0.1:8787";
pub const DESK_PORT: u16 = 8787;
/// Protocol version carried over from SpotifyDeskController shared messages.
pub const DESK_PROTOCOL_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeskBridgeConfig {
    pub bind_addr: String,
    pub sync_faceplate: bool,
    pub protocol_version: u32,
}

impl Default for DeskBridgeConfig {
    fn default() -> Self {
        Self {
            bind_addr: DESK_BIND_ADDR.to_string(),
            sync_faceplate: true,
            protocol_version: DESK_PROTOCOL_VERSION,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loopback_bind_is_locked_to_8787() {
        let config = DeskBridgeConfig::default();
        assert_eq!(config.bind_addr, "127.0.0.1:8787");
        assert_eq!(config.protocol_version, 1);
        assert!(config.sync_faceplate);
    }
}
