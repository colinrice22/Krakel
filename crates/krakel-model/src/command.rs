use serde::{Deserialize, Serialize};

use crate::types::{FaceplateId, RepeatMode, WindowMode};

/// Unified command channel: desktop UI, Krakel Desk, and hotkeys all map here.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Command {
    TogglePlay,
    Play,
    Pause,
    Next,
    Prev,
    Seek {
        position_ms: u64,
    },
    SetVolume {
        volume: f32,
    },
    SetShuffle {
        enabled: bool,
    },
    SetRepeat {
        mode: RepeatMode,
    },
    ToggleLike {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        uri: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        liked: Option<bool>,
    },
    Search {
        query: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        limit: Option<u32>,
    },
    ListPlaylists,
    PlaylistItems {
        playlist_uri: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        offset: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        limit: Option<u32>,
    },
    PlayContext {
        uri: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        track_uri: Option<String>,
    },
    PlayLiked {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        track_uri: Option<String>,
    },
    PlayLocal {
        local_id: String,
    },
    AddToQueue {
        uri: String,
    },
    RemoveFromQueue {
        uid: String,
    },
    ClearQueue,
    SetFaceplate {
        faceplate: FaceplateId,
    },
    SetWindowMode {
        mode: WindowMode,
    },
    SetSleepTimer {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        minutes: Option<u32>,
    },
}

impl Command {
    pub fn name(&self) -> &'static str {
        match self {
            Self::TogglePlay => "togglePlay",
            Self::Play => "play",
            Self::Pause => "pause",
            Self::Next => "next",
            Self::Prev => "prev",
            Self::Seek { .. } => "seek",
            Self::SetVolume { .. } => "setVolume",
            Self::SetShuffle { .. } => "setShuffle",
            Self::SetRepeat { .. } => "setRepeat",
            Self::ToggleLike { .. } => "toggleLike",
            Self::Search { .. } => "search",
            Self::ListPlaylists => "listPlaylists",
            Self::PlaylistItems { .. } => "playlistItems",
            Self::PlayContext { .. } => "playContext",
            Self::PlayLiked { .. } => "playLiked",
            Self::PlayLocal { .. } => "playLocal",
            Self::AddToQueue { .. } => "addToQueue",
            Self::RemoveFromQueue { .. } => "removeFromQueue",
            Self::ClearQueue => "clearQueue",
            Self::SetFaceplate { .. } => "setFaceplate",
            Self::SetWindowMode { .. } => "setWindowMode",
            Self::SetSleepTimer { .. } => "setSleepTimer",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_seek_with_camel_case_fields() {
        let json = serde_json::to_value(Command::Seek { position_ms: 1234 }).unwrap();
        assert_eq!(json["cmd"], "seek");
        assert_eq!(json["positionMs"], 1234);
    }

    #[test]
    fn roundtrips_volume_and_repeat() {
        let cmd = Command::SetVolume { volume: 0.42 };
        let text = serde_json::to_string(&cmd).unwrap();
        let back: Command = serde_json::from_str(&text).unwrap();
        assert_eq!(back, cmd);

        let repeat = Command::SetRepeat {
            mode: RepeatMode::Context,
        };
        let value = serde_json::to_value(&repeat).unwrap();
        assert_eq!(value["cmd"], "setRepeat");
        assert_eq!(value["mode"], "context");
    }

    #[test]
    fn roundtrips_faceplate_and_window_mode() {
        let cmd = Command::SetFaceplate {
            faceplate: FaceplateId::AquaticOel,
        };
        let value = serde_json::to_value(&cmd).unwrap();
        assert_eq!(value["cmd"], "setFaceplate");
        assert_eq!(value["faceplate"], "aquatic_oel");

        let mode = Command::SetWindowMode {
            mode: WindowMode::Workbench,
        };
        let back: Command = serde_json::from_str(&serde_json::to_string(&mode).unwrap()).unwrap();
        assert_eq!(back, mode);
    }

    #[test]
    fn omitted_optional_fields_stay_omitted() {
        let value = serde_json::to_value(Command::PlayLiked { track_uri: None }).unwrap();
        assert_eq!(value["cmd"], "playLiked");
        assert!(value.get("trackUri").is_none());
    }

    #[test]
    fn names_are_stable() {
        assert_eq!(Command::TogglePlay.name(), "togglePlay");
        assert_eq!(
            Command::PlaylistItems {
                playlist_uri: "spotify:playlist:1".into(),
                offset: None,
                limit: None,
            }
            .name(),
            "playlistItems"
        );
    }
}
