use serde::{Deserialize, Serialize};

/// Outcome of syncing a track to a connected iOS device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IosSyncStatus {
    Synced,
    Pending,
    Failed(String),
}

impl IosSyncStatus {
    pub fn is_synced(&self) -> bool {
        matches!(self, Self::Synced)
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::Synced => "synced",
            Self::Pending => "pending",
            Self::Failed(_) => "failed",
        }
    }
}

/// Per-device opt-in configuration for USB iOS sync.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct IosDeviceConfig {
    pub udid: String,
    pub enabled: bool,
    pub prune_deleted: bool,
}

impl IosDeviceConfig {
    pub fn new(udid: impl Into<String>) -> Self {
        Self {
            udid: udid.into(),
            enabled: false,
            prune_deleted: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_helpers() {
        assert!(IosSyncStatus::Synced.is_synced());
        assert_eq!(IosSyncStatus::Pending.label(), "pending");
        assert_eq!(IosSyncStatus::Failed("boom".into()).label(), "failed");
    }

    #[test]
    fn status_roundtrips_json() {
        let failed = IosSyncStatus::Failed("disk full".into());
        let json = serde_json::to_string(&failed).unwrap();
        assert_eq!(json, r#"{"failed":"disk full"}"#);
        let back: IosSyncStatus = serde_json::from_str(&json).unwrap();
        assert_eq!(back, failed);
    }

    #[test]
    fn device_config_defaults_are_disabled() {
        let device = IosDeviceConfig::new("00008110-001A");
        assert!(!device.enabled);
        assert!(!device.prune_deleted);
        let roundtrip: IosDeviceConfig =
            serde_json::from_str(&serde_json::to_string(&device).unwrap()).unwrap();
        assert_eq!(roundtrip, device);
    }
}
