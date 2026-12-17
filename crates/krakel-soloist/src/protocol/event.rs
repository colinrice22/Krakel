use std::time::Instant;

use krakel_model::RepeatMode;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::entity::Entity;
use super::ProtocolError;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Position {
    pub position_ms: u64,
    pub timestamp_ms: u64,
    pub speed: f32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PlaybackOptions {
    pub shuffle: bool,
    pub repeat: String,
    pub playback_speed: Option<f32>,
}

impl PlaybackOptions {
    pub fn repeat_mode(&self) -> RepeatMode {
        RepeatMode::from_wire(&self.repeat).unwrap_or_default()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PlaybackState {
    pub status: String,
    pub item: Option<Entity>,
    pub context: Option<Entity>,
    pub position: Position,
    pub volume: u8,
    pub is_active: bool,
    pub options: PlaybackOptions,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct QueueEntry {
    pub uid: String,
    pub source: Option<String>,
    pub item: Option<Entity>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QueueSnapshot {
    pub previous: Vec<QueueEntry>,
    pub upcoming: Vec<QueueEntry>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    AuthState {
        logged_in: bool,
        is_active: bool,
        device_name: String,
    },
    PlaybackState(Box<PlaybackState>),
    TrackChanged {
        item: Option<Entity>,
    },
    PlaybackChanged {
        status: String,
    },
    VolumeChanged {
        volume: u8,
    },
    DeviceChanged {
        is_active: bool,
        device_name: String,
    },
    ContextChanged {
        context: Option<Entity>,
    },
    OptionsChanged {
        options: PlaybackOptions,
    },
    PositionSync {
        position: Position,
        received_at: Instant,
    },
    QueueChanged {
        previous: Vec<QueueEntry>,
        upcoming: Vec<QueueEntry>,
    },
    CommandResult {
        command: String,
    },
    Error {
        message: String,
    },
    Unknown(Value),
}

fn parse<T: for<'de> Deserialize<'de>>(value: Value) -> Result<T, ProtocolError> {
    serde_json::from_value(value).map_err(|err| ProtocolError::Payload(err.to_string()))
}

fn optional_entity(value: &Value, key: &str) -> Result<Option<Entity>, ProtocolError> {
    match value.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(entity) => parse(entity.clone()).map(Some),
    }
}

fn text(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

impl Event {
    pub fn from_json(input: &str) -> Result<Self, ProtocolError> {
        let value: Value = serde_json::from_str(input)?;
        let kind = text(&value, "type");
        let event = match kind.as_str() {
            "auth_state" => Event::AuthState {
                logged_in: value
                    .get("logged_in")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                is_active: value
                    .get("is_active")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                device_name: text(&value, "device_name"),
            },
            "playback_state" => Event::PlaybackState(Box::new(parse(value)?)),
            "track_changed" => Event::TrackChanged {
                item: optional_entity(&value, "item")?,
            },
            "playback_changed" => Event::PlaybackChanged {
                status: text(&value, "status"),
            },
            "volume_changed" => Event::VolumeChanged {
                volume: value.get("volume").and_then(Value::as_u64).unwrap_or(0) as u8,
            },
            "device_changed" => Event::DeviceChanged {
                is_active: value
                    .get("is_active")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                device_name: text(&value, "device_name"),
            },
            "context_changed" => Event::ContextChanged {
                context: optional_entity(&value, "context")?,
            },
            "options_changed" => Event::OptionsChanged {
                options: match value.get("options") {
                    Some(options) => parse(options.clone())?,
                    None => PlaybackOptions::default(),
                },
            },
            "position_sync" => Event::PositionSync {
                position: match value.get("position") {
                    Some(position) => parse(position.clone())?,
                    None => Position::default(),
                },
                received_at: Instant::now(),
            },
            "queue_changed" => Event::QueueChanged {
                previous: parse(value.get("previous").cloned().unwrap_or(json!([])))?,
                upcoming: parse(value.get("upcoming").cloned().unwrap_or(json!([])))?,
            },
            "command_result" => Event::CommandResult {
                command: text(&value, "command"),
            },
            "error" => Event::Error {
                message: text(&value, "message"),
            },
            _ => Event::Unknown(value),
        };
        Ok(event)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_auth_and_playback_state() {
        let auth = Event::from_json(
            r#"{"type":"auth_state","logged_in":true,"is_active":true,"device_name":"Krakel PC"}"#,
        )
        .unwrap();
        assert_eq!(
            auth,
            Event::AuthState {
                logged_in: true,
                is_active: true,
                device_name: "Krakel PC".into()
            }
        );

        let playback = Event::from_json(
            r#"{"type":"playback_state","status":"playing","item":{"uri":"spotify:track:1","entity_type":"track","decorations":{"identity":{"name":"Song"},"playback":{"duration_ms":1000,"content_ratings":["explicit"]}}},"position":{"position_ms":10,"timestamp_ms":20,"speed":1.0},"volume":65,"is_active":true,"options":{"shuffle":false,"repeat":"context"}}"#,
        )
        .unwrap();
        match playback {
            Event::PlaybackState(state) => {
                assert_eq!(state.status, "playing");
                assert_eq!(state.volume, 65);
                assert_eq!(state.options.repeat_mode(), RepeatMode::Context);
                let track = state.item.unwrap().to_track().unwrap();
                assert_eq!(track.title, "Song");
                assert!(track.is_explicit);
            }
            other => panic!("unexpected event: {other:?}"),
        }
    }

    #[test]
    fn parses_errors_unknown_and_queue() {
        let error =
            Event::from_json(r#"{"type":"error","message":"command requires authentication"}"#)
                .unwrap();
        assert_eq!(
            error,
            Event::Error {
                message: "command requires authentication".into()
            }
        );
        let unknown = Event::from_json(r#"{"type":"future_event","x":1}"#).unwrap();
        assert!(matches!(unknown, Event::Unknown(_)));

        let queue = Event::from_json(
            r#"{"type":"queue_changed","previous":[],"upcoming":[{"uid":"spotify:track:2","source":"context","item":{"uri":"spotify:track:2","entity_type":"track","decorations":{"identity":{"name":"Next"}}}}]}"#,
        )
        .unwrap();
        match queue {
            Event::QueueChanged { upcoming, .. } => {
                assert_eq!(upcoming.len(), 1);
                assert_eq!(upcoming[0].uid, "spotify:track:2");
            }
            other => panic!("unexpected event: {other:?}"),
        }
    }

    #[test]
    fn parses_granular_events() {
        let volume = Event::from_json(r#"{"type":"volume_changed","volume":42}"#).unwrap();
        assert_eq!(volume, Event::VolumeChanged { volume: 42 });
        let start = Instant::now();
        let position = Event::from_json(
            r#"{"type":"position_sync","position":{"position_ms":45000,"timestamp_ms":1,"speed":0.0}}"#,
        )
        .unwrap();
        let end = Instant::now();
        assert!(matches!(
            &position,
            Event::PositionSync { position, received_at }
                if position.position_ms == 45000 && *received_at >= start && *received_at <= end
        ));
        let result = Event::from_json(r#"{"type":"command_result","command":"pause"}"#).unwrap();
        assert_eq!(
            result,
            Event::CommandResult {
                command: "pause".into()
            }
        );
    }
}
