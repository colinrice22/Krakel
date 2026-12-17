//! Native Discord Rich Presence IPC client (no SDK, no subprocess).
//!
//! Connects lazily to the local Discord socket/pipe, retries at most once per
//! 15 seconds while Discord is absent, and fails silently without log spam.

use std::io::{Read, Write};
use std::time::{Duration, Instant};

use krakel_model::PlayerState;
use serde_json::{json, Value};

use crate::presence::{format_activity, DiscordActivity};

pub const BACKOFF: Duration = Duration::from_secs(15);
pub const OP_HANDSHAKE: u32 = 0;
pub const OP_FRAME: u32 = 1;
pub const MAX_FRAME_LEN: usize = 64 * 1024;
pub const CLIENT_ID_ENV: &str = "KRAKEL_DISCORD_CLIENT_ID";

pub trait IpcStream: Read + Write + Send {}
impl<T: Read + Write + Send> IpcStream for T {}

pub fn handshake_payload(client_id: &str) -> Value {
    json!({ "v": 1, "client_id": client_id.trim() })
}

/// `SET_ACTIVITY` command payload; `None` clears the activity.
pub fn set_activity_payload(pid: u32, activity: Option<&DiscordActivity>, nonce: &str) -> Value {
    let activity = match activity {
        Some(activity) => activity.to_json(),
        None => Value::Null,
    };
    json!({
        "cmd": "SET_ACTIVITY",
        "args": { "pid": pid, "activity": activity },
        "nonce": nonce,
    })
}

/// Encode a Discord IPC frame: 32-bit LE opcode, 32-bit LE length, JSON body.
pub fn encode_frame(opcode: u32, payload: &Value) -> Vec<u8> {
    let body = serde_json::to_vec(payload).unwrap_or_default();
    let mut frame = Vec::with_capacity(8 + body.len());
    frame.extend_from_slice(&opcode.to_le_bytes());
    frame.extend_from_slice(&(body.len() as u32).to_le_bytes());
    frame.extend_from_slice(&body);
    frame
}

pub fn decode_frame(data: &[u8]) -> Option<(u32, Value)> {
    if data.len() < 8 {
        return None;
    }
    let opcode = u32::from_le_bytes(data[0..4].try_into().ok()?);
    let len = u32::from_le_bytes(data[4..8].try_into().ok()?) as usize;
    if len > MAX_FRAME_LEN || data.len() < 8 + len {
        return None;
    }
    let payload = serde_json::from_slice(&data[8..8 + len]).ok()?;
    Some((opcode, payload))
}

#[cfg(windows)]
fn connect_ipc() -> Option<Box<dyn IpcStream>> {
    for index in 0..10 {
        let path = format!(r"\\.\pipe\discord-ipc-{index}");
        if let Ok(file) = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&path)
        {
            return Some(Box::new(file));
        }
    }
    None
}

#[cfg(unix)]
fn connect_ipc() -> Option<Box<dyn IpcStream>> {
    use std::os::unix::net::UnixStream;
    use std::path::PathBuf;

    let base = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    for index in 0..10 {
        let path = base.join(format!("discord-ipc-{index}"));
        if let Ok(stream) = UnixStream::connect(path) {
            return Some(Box::new(stream));
        }
    }
    None
}

#[cfg(not(any(windows, unix)))]
fn connect_ipc() -> Option<Box<dyn IpcStream>> {
    None
}

pub struct DiscordRpc {
    client_id: String,
    stream: Option<Box<dyn IpcStream>>,
    next_attempt: Option<Instant>,
    nonce: u64,
    pid: u32,
}

impl DiscordRpc {
    pub fn new(client_id: impl Into<String>) -> Self {
        Self {
            client_id: client_id.into(),
            stream: None,
            next_attempt: None,
            nonce: 0,
            pid: std::process::id(),
        }
    }

    pub fn from_env() -> Self {
        Self::new(std::env::var(CLIENT_ID_ENV).unwrap_or_default())
    }

    pub fn client_id(&self) -> &str {
        &self.client_id
    }

    pub fn is_configured(&self) -> bool {
        !self.client_id.trim().is_empty()
    }

    pub fn is_connected(&self) -> bool {
        self.stream.is_some()
    }

    pub fn can_attempt(&self, now: Instant) -> bool {
        self.stream.is_some() || self.next_attempt.is_none_or(|at| now >= at)
    }

    fn mark_disconnected(&mut self, now: Instant) {
        self.stream = None;
        self.next_attempt = Some(now + BACKOFF);
    }

    fn next_nonce(&mut self) -> String {
        self.nonce = self.nonce.wrapping_add(1);
        format!("krakel-{}-{}", self.pid, self.nonce)
    }

    fn connect(&mut self, now: Instant) -> bool {
        let Some(mut stream) = connect_ipc() else {
            self.mark_disconnected(now);
            return false;
        };
        let frame = encode_frame(OP_HANDSHAKE, &handshake_payload(&self.client_id));
        if stream
            .write_all(&frame)
            .and_then(|_| stream.flush())
            .is_err()
        {
            self.mark_disconnected(now);
            return false;
        }
        self.stream = Some(stream);
        self.next_attempt = None;
        true
    }

    fn send(&mut self, opcode: u32, payload: &Value, now: Instant) -> bool {
        let Some(stream) = self.stream.as_mut() else {
            return false;
        };
        let frame = encode_frame(opcode, payload);
        let sent = stream
            .write_all(&frame)
            .and_then(|_| stream.flush())
            .is_ok();
        if !sent {
            self.mark_disconnected(now);
        }
        sent
    }

    pub fn publish_at(&mut self, activity: &DiscordActivity, now: Instant) -> bool {
        if !self.is_configured() {
            return false;
        }
        if self.stream.is_none() && (!self.can_attempt(now) || !self.connect(now)) {
            return false;
        }
        let nonce = self.next_nonce();
        let payload = set_activity_payload(self.pid, Some(activity), &nonce);
        self.send(OP_FRAME, &payload, now)
    }

    pub fn publish(&mut self, activity: &DiscordActivity) -> bool {
        self.publish_at(activity, Instant::now())
    }

    pub fn clear(&mut self) -> bool {
        if self.stream.is_none() {
            return false;
        }
        let nonce = self.next_nonce();
        let payload = set_activity_payload(self.pid, None, &nonce);
        self.send(OP_FRAME, &payload, Instant::now())
    }

    pub fn update_state(&mut self, state: &PlayerState, now_ms: u64, now_unix_secs: u64) -> bool {
        match format_activity(state, now_ms, now_unix_secs) {
            Some(activity) => self.publish(&activity),
            None => self.clear(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::presence::DiscordButton;
    use krakel_model::Track;

    fn activity() -> DiscordActivity {
        DiscordActivity {
            details: "Song".into(),
            state: "Artist".into(),
            large_text: Some("Album".into()),
            small_text: Some("Krakel • LOCAL".into()),
            start_timestamp: Some(100),
            end_timestamp: Some(200),
            button: Some(DiscordButton {
                label: "Open in Spotify".into(),
                url: "https://open.spotify.com/track/abc".into(),
            }),
        }
    }

    #[test]
    fn frames_roundtrip_little_endian_header() {
        let payload = json!({ "v": 1, "client_id": "123" });
        let frame = encode_frame(OP_HANDSHAKE, &payload);
        assert_eq!(&frame[0..4], &[0, 0, 0, 0]);
        let len = u32::from_le_bytes(frame[4..8].try_into().unwrap()) as usize;
        assert_eq!(frame.len(), 8 + len);
        let (opcode, decoded) = decode_frame(&frame).unwrap();
        assert_eq!(opcode, OP_HANDSHAKE);
        assert_eq!(decoded, payload);
        assert!(decode_frame(&frame[..4]).is_none());
    }

    #[test]
    fn payload_maps_activity_and_clear() {
        let value = set_activity_payload(42, Some(&activity()), "nonce-1");
        assert_eq!(value["cmd"], "SET_ACTIVITY");
        assert_eq!(value["args"]["pid"], 42);
        assert_eq!(value["args"]["activity"]["type"], 2);
        assert_eq!(value["args"]["activity"]["details"], "Song");
        assert_eq!(value["nonce"], "nonce-1");

        let clear = set_activity_payload(42, None, "nonce-2");
        assert!(clear["args"]["activity"].is_null());
    }

    #[test]
    fn unconfigured_client_never_connects() {
        let mut rpc = DiscordRpc::new("   ");
        assert!(!rpc.is_configured());
        assert!(!rpc.publish(&activity()));
        assert!(!rpc.is_connected());
    }

    #[test]
    fn failure_backs_off_for_fifteen_seconds() {
        let mut rpc = DiscordRpc::new("123456789");
        let now = Instant::now();
        rpc.mark_disconnected(now);
        assert!(!rpc.can_attempt(now + Duration::from_secs(14)));
        assert!(!rpc.can_attempt(now + Duration::from_secs(15) - Duration::from_millis(1)));
        assert!(rpc.can_attempt(now + Duration::from_secs(15)));
        assert!(rpc.can_attempt(now + Duration::from_secs(30)));
    }

    #[test]
    fn client_id_env_defaults_to_empty() {
        let mut rpc = DiscordRpc::new("");
        assert!(!rpc.is_configured());
        rpc.client_id = "abc".into();
        assert!(rpc.is_configured());
    }

    #[test]
    #[ignore = "requires a running Discord client and KRAKEL_DISCORD_CLIENT_ID"]
    fn live_discord_publish_and_clear() {
        let client_id = std::env::var(CLIENT_ID_ENV).unwrap_or_default();
        if client_id.trim().is_empty() {
            return;
        }
        let mut rpc = DiscordRpc::new(client_id);
        let mut state = PlayerState {
            track: Some(
                Track::new("spotify:track:live", "Live Test", vec!["Krakel".into()])
                    .with_album("Offline Tests")
                    .with_duration_ms(120_000),
            ),
            ..PlayerState::default()
        };
        state.start_playing(0);
        let _ = rpc.update_state(&state, 0, 1_700_000_000);
        let _ = rpc.clear();
    }
}
