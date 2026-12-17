use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

/// Where a track's audio comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AudioSource {
    #[default]
    Spotify,
    Local,
    Sync,
}

impl AudioSource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Spotify => "spotify",
            Self::Local => "local",
            Self::Sync => "sync",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Spotify => "SOLOIST",
            Self::Local => "LOCAL",
            Self::Sync => "SYNC",
        }
    }
}

impl fmt::Display for AudioSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for AudioSource {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.to_ascii_lowercase().as_str() {
            "spotify" | "soloist" => Ok(Self::Spotify),
            "local" => Ok(Self::Local),
            "sync" => Ok(Self::Sync),
            other => Err(format!("unknown audio source: {other}")),
        }
    }
}

/// Repeat mode compatible with both Soloist WS and the legacy 0/1/2 desk protocol.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum RepeatMode {
    #[default]
    Off,
    Context,
    Track,
}

impl RepeatMode {
    pub fn as_wire(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Context => "context",
            Self::Track => "track",
        }
    }

    pub fn from_wire(value: &str) -> Option<Self> {
        match value.to_ascii_lowercase().as_str() {
            "off" | "0" => Some(Self::Off),
            "context" | "all" | "1" => Some(Self::Context),
            "track" | "one" | "2" => Some(Self::Track),
            _ => None,
        }
    }

    pub fn as_legacy_u8(self) -> u8 {
        match self {
            Self::Off => 0,
            Self::Context => 1,
            Self::Track => 2,
        }
    }

    pub fn from_legacy_u8(value: u8) -> Self {
        match value {
            1 => Self::Context,
            2 => Self::Track,
            _ => Self::Off,
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Off => Self::Context,
            Self::Context => Self::Track,
            Self::Track => Self::Off,
        }
    }
}

impl fmt::Display for RepeatMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_wire())
    }
}

impl FromStr for RepeatMode {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::from_wire(value).ok_or_else(|| format!("unknown repeat mode: {value}"))
    }
}

/// Built-in hardware faceplates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum FaceplateId {
    #[default]
    OlivePoly,
    AquaticOel,
}

impl FaceplateId {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::OlivePoly => "olive_poly",
            Self::AquaticOel => "aquatic_oel",
        }
    }

    pub fn asset_dir(self) -> &'static str {
        match self {
            Self::OlivePoly => "assets/faceplates/olive_poly",
            Self::AquaticOel => "assets/faceplates/aquatic_oel",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::OlivePoly => "Scuffed Olive Polycarbonate",
            Self::AquaticOel => "Frosted Aquatic OEL",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::OlivePoly => Self::AquaticOel,
            Self::AquaticOel => Self::OlivePoly,
        }
    }
}

impl fmt::Display for FaceplateId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for FaceplateId {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.to_ascii_lowercase().as_str() {
            "olive_poly" | "olive" => Ok(Self::OlivePoly),
            "aquatic_oel" | "aquatic" | "oel" => Ok(Self::AquaticOel),
            other => Err(format!("unknown faceplate: {other}")),
        }
    }
}

/// Mode A compact Master Deck or Mode B expanded Full Workbench.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum WindowMode {
    #[default]
    Deck,
    Workbench,
}

impl WindowMode {
    pub fn toggle(self) -> Self {
        match self {
            Self::Deck => Self::Workbench,
            Self::Workbench => Self::Deck,
        }
    }

    pub fn is_workbench(self) -> bool {
        matches!(self, Self::Workbench)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeat_mode_maps_legacy_and_wire_values() {
        assert_eq!(RepeatMode::from_wire("off"), Some(RepeatMode::Off));
        assert_eq!(RepeatMode::from_wire("CONTEXT"), Some(RepeatMode::Context));
        assert_eq!(RepeatMode::from_wire("track"), Some(RepeatMode::Track));
        assert_eq!(RepeatMode::from_wire("nope"), None);

        assert_eq!(RepeatMode::Off.as_legacy_u8(), 0);
        assert_eq!(RepeatMode::Context.as_legacy_u8(), 1);
        assert_eq!(RepeatMode::Track.as_legacy_u8(), 2);
        assert_eq!(RepeatMode::from_legacy_u8(9), RepeatMode::Off);
    }

    #[test]
    fn repeat_mode_cycles() {
        assert_eq!(RepeatMode::Off.next(), RepeatMode::Context);
        assert_eq!(RepeatMode::Context.next(), RepeatMode::Track);
        assert_eq!(RepeatMode::Track.next(), RepeatMode::Off);
    }

    #[test]
    fn faceplate_roundtrip_and_serde() {
        let json = serde_json::to_string(&FaceplateId::AquaticOel).unwrap();
        assert_eq!(json, "\"aquatic_oel\"");
        let parsed: FaceplateId = serde_json::from_str("\"olive_poly\"").unwrap();
        assert_eq!(parsed, FaceplateId::OlivePoly);
        assert_eq!(FaceplateId::OlivePoly.next(), FaceplateId::AquaticOel);
        assert_eq!(
            "aquatic".parse::<FaceplateId>().unwrap(),
            FaceplateId::AquaticOel
        );
        assert!("neon".parse::<FaceplateId>().is_err());
    }

    #[test]
    fn window_mode_toggles() {
        assert_eq!(WindowMode::Deck.toggle(), WindowMode::Workbench);
        assert!(WindowMode::Workbench.is_workbench());
        assert!(!WindowMode::Deck.is_workbench());
    }

    #[test]
    fn audio_source_labels_and_parse() {
        assert_eq!(AudioSource::Spotify.label(), "SOLOIST");
        assert_eq!(AudioSource::Local.label(), "LOCAL");
        assert_eq!(
            "soloist".parse::<AudioSource>().unwrap(),
            AudioSource::Spotify
        );
        assert!("tape".parse::<AudioSource>().is_err());
    }
}
