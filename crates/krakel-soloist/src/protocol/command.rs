use krakel_model::RepeatMode;
use serde_json::{json, Value};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SoloistCommand {
    GetAuthState,
    GetState,
    GetQueue { limit: Option<u32> },
    Play { uri: Option<String> },
    Pause,
    SkipNext,
    SkipPrev,
    Seek { position_ms: u64 },
    SetVolume { volume: u8 },
    SetShuffle { enabled: bool },
    SetRepeatContext { enabled: bool },
    SetRepeatTrack { enabled: bool },
    AddToQueue { uri: String },
    Activate,
    Deactivate,
}

impl SoloistCommand {
    pub fn to_json(&self) -> Value {
        match self {
            Self::GetAuthState => json!({"type": "command", "command": "get_auth_state"}),
            Self::GetState => json!({"type": "command", "command": "get_state"}),
            Self::GetQueue { limit } => match limit {
                Some(limit) => json!({"type": "command", "command": "get_queue", "limit": limit}),
                None => json!({"type": "command", "command": "get_queue"}),
            },
            Self::Play { uri } => match uri {
                Some(uri) => json!({"type": "command", "command": "play", "uri": uri}),
                None => json!({"type": "command", "command": "play"}),
            },
            Self::Pause => json!({"type": "command", "command": "pause"}),
            Self::SkipNext => json!({"type": "command", "command": "skip_next"}),
            Self::SkipPrev => json!({"type": "command", "command": "skip_prev"}),
            Self::Seek { position_ms } => {
                json!({"type": "command", "command": "seek", "position_ms": position_ms})
            }
            Self::SetVolume { volume } => {
                json!({"type": "command", "command": "set_volume", "volume": (*volume).min(100)})
            }
            Self::SetShuffle { enabled } => {
                json!({"type": "command", "command": "set_shuffle", "enabled": enabled})
            }
            Self::SetRepeatContext { enabled } => {
                json!({"type": "command", "command": "set_repeat_context", "enabled": enabled})
            }
            Self::SetRepeatTrack { enabled } => {
                json!({"type": "command", "command": "set_repeat_track", "enabled": enabled})
            }
            Self::AddToQueue { uri } => {
                json!({"type": "command", "command": "add_to_queue", "uri": uri})
            }
            Self::Activate => json!({"type": "command", "command": "activate"}),
            Self::Deactivate => json!({"type": "command", "command": "deactivate"}),
        }
    }

    /// Soloist needs two repeat commands to set a mode.
    pub fn repeat_sequence(mode: RepeatMode) -> [Self; 2] {
        match mode {
            RepeatMode::Off => [
                Self::SetRepeatTrack { enabled: false },
                Self::SetRepeatContext { enabled: false },
            ],
            RepeatMode::Context => [
                Self::SetRepeatTrack { enabled: false },
                Self::SetRepeatContext { enabled: true },
            ],
            RepeatMode::Track => [
                Self::SetRepeatContext { enabled: false },
                Self::SetRepeatTrack { enabled: true },
            ],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_commands_with_soloist_names() {
        assert_eq!(
            SoloistCommand::Seek { position_ms: 42 }.to_json(),
            json!({"type":"command","command":"seek","position_ms":42})
        );
        assert_eq!(
            SoloistCommand::Play {
                uri: Some("spotify:track:1".into())
            }
            .to_json(),
            json!({"type":"command","command":"play","uri":"spotify:track:1"})
        );
        assert_eq!(
            SoloistCommand::GetQueue { limit: Some(10) }.to_json(),
            json!({"type":"command","command":"get_queue","limit":10})
        );
    }

    #[test]
    fn repeat_sequence_matches_documented_coordination() {
        let off = SoloistCommand::repeat_sequence(RepeatMode::Off);
        assert_eq!(off[0], SoloistCommand::SetRepeatTrack { enabled: false });
        assert_eq!(off[1], SoloistCommand::SetRepeatContext { enabled: false });

        let context = SoloistCommand::repeat_sequence(RepeatMode::Context);
        assert_eq!(
            context[0],
            SoloistCommand::SetRepeatTrack { enabled: false }
        );
        assert_eq!(
            context[1],
            SoloistCommand::SetRepeatContext { enabled: true }
        );

        let track = SoloistCommand::repeat_sequence(RepeatMode::Track);
        assert_eq!(
            track[0],
            SoloistCommand::SetRepeatContext { enabled: false }
        );
        assert_eq!(track[1], SoloistCommand::SetRepeatTrack { enabled: true });
    }

    #[test]
    fn volume_is_capped() {
        let value = SoloistCommand::SetVolume { volume: 200 }.to_json();
        assert_eq!(value["volume"], 100);
    }
}
