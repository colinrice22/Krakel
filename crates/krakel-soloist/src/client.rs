use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use krakel_model::RepeatMode;
use tokio::net::TcpStream;
use tokio::time::Instant;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

use crate::protocol::{Event, ProtocolError, QueueSnapshot, SoloistCommand};

pub type SoloistSocket = WebSocketStream<MaybeTlsStream<TcpStream>>;
pub const DEFAULT_COMMAND_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, thiserror::Error)]
pub enum SoloistError {
    #[error("WebSocket error: {0}")]
    Ws(#[from] tokio_tungstenite::tungstenite::Error),
    #[error("protocol error: {0}")]
    Protocol(#[from] ProtocolError),
    #[error("soloist process error: {0}")]
    Process(String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("timed out waiting for Soloist response: {0}")]
    Timeout(String),
    #[error("Soloist rejected command: {0}")]
    Remote(String),
}

pub struct SoloistClient {
    socket: SoloistSocket,
    active: bool,
    last_error: Option<String>,
    command_timeout: Duration,
}

impl SoloistClient {
    pub async fn connect(url: &str) -> Result<Self, SoloistError> {
        let (socket, _response) = connect_async(url).await?;
        Ok(Self {
            socket,
            active: false,
            last_error: None,
            command_timeout: DEFAULT_COMMAND_TIMEOUT,
        })
    }

    pub fn set_command_timeout(&mut self, timeout: Duration) {
        self.command_timeout = timeout;
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    pub async fn send_command(&mut self, command: &SoloistCommand) -> Result<(), SoloistError> {
        let text = command.to_json().to_string();
        self.socket.send(Message::Text(text.into())).await?;
        Ok(())
    }

    pub async fn next_event(&mut self, wait: Duration) -> Result<Option<Event>, SoloistError> {
        let deadline = Instant::now() + wait;
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Ok(None);
            }
            let next = tokio::time::timeout(remaining, self.socket.next()).await;
            match next {
                Err(_) => return Ok(None),
                Ok(None) => return Ok(None),
                Ok(Some(Ok(Message::Text(text)))) => {
                    let event = Event::from_json(text.as_str())?;
                    self.observe(&event);
                    return Ok(Some(event));
                }
                Ok(Some(Ok(Message::Ping(payload)))) => {
                    self.socket.send(Message::Pong(payload)).await?;
                }
                Ok(Some(Ok(Message::Close(_)))) => return Ok(None),
                Ok(Some(Ok(_))) => continue,
                Ok(Some(Err(err))) => return Err(SoloistError::Ws(err)),
            }
        }
    }

    pub async fn wait_for<F>(
        &mut self,
        wait: Duration,
        mut predicate: F,
    ) -> Result<Option<Event>, SoloistError>
    where
        F: FnMut(&Event) -> bool,
    {
        let deadline = Instant::now() + wait;
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Ok(None);
            }
            match self.next_event(remaining).await? {
                Some(event) if predicate(&event) => return Ok(Some(event)),
                Some(_) => continue,
                None => return Ok(None),
            }
        }
    }

    fn observe(&mut self, event: &Event) {
        match event {
            Event::PlaybackState(state) => self.active = state.is_active,
            Event::DeviceChanged { is_active, .. } => self.active = *is_active,
            Event::AuthState { is_active, .. } => self.active = *is_active,
            Event::Error { message } => self.last_error = Some(message.clone()),
            _ => {}
        }
    }

    async fn wait_for_activate_ack(&mut self, wait: Duration) -> Result<(), SoloistError> {
        let deadline = Instant::now() + wait;
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(SoloistError::Timeout("activate acknowledgement".into()));
            }
            match self.next_event(remaining).await? {
                Some(Event::CommandResult { command }) if command == "activate" => {
                    self.active = true;
                    return Ok(());
                }
                Some(Event::DeviceChanged {
                    is_active: true, ..
                }) => {
                    self.active = true;
                    return Ok(());
                }
                Some(Event::PlaybackState(state)) if state.is_active => {
                    self.active = true;
                    return Ok(());
                }
                Some(Event::Error { message }) => return Err(SoloistError::Remote(message)),
                Some(_) => continue,
                None => return Err(SoloistError::Timeout("activate acknowledgement".into())),
            }
        }
    }

    async fn await_reply(&mut self, command: &str, wait: Duration) -> Result<(), SoloistError> {
        let deadline = Instant::now() + wait;
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(SoloistError::Timeout(command.to_string()));
            }
            match self.next_event(remaining).await? {
                Some(Event::CommandResult { command: got }) if got == command => return Ok(()),
                Some(Event::Error { message }) => return Err(SoloistError::Remote(message)),
                Some(_) => continue,
                None if command == "deactivate" => return Ok(()),
                None => return Err(SoloistError::Timeout(command.to_string())),
            }
        }
    }

    async fn execute(&mut self, command: SoloistCommand) -> Result<(), SoloistError> {
        let wait = self.command_timeout;
        let name = command.wire_name();
        self.send_command(&command).await?;
        self.await_reply(name, wait).await
    }

    /// Send `activate` and wait for an acknowledgement unless already active.
    pub async fn activate(&mut self) -> Result<(), SoloistError> {
        if self.active {
            return Ok(());
        }
        self.send_command(&SoloistCommand::Activate).await?;
        let wait = self.command_timeout;
        self.wait_for_activate_ack(wait).await
    }

    /// Activation is acknowledged before `play` is sent.
    pub async fn play(&mut self, uri: Option<String>) -> Result<(), SoloistError> {
        self.activate().await?;
        self.execute(SoloistCommand::Play { uri }).await
    }

    pub async fn play_uri(&mut self, uri: impl Into<String>) -> Result<(), SoloistError> {
        self.play(Some(uri.into())).await
    }

    pub async fn pause(&mut self) -> Result<(), SoloistError> {
        self.execute(SoloistCommand::Pause).await
    }

    pub async fn stop(&mut self) -> Result<(), SoloistError> {
        self.pause().await?;
        self.seek(0).await
    }

    pub async fn skip_next(&mut self) -> Result<(), SoloistError> {
        self.execute(SoloistCommand::SkipNext).await
    }

    pub async fn skip_prev(&mut self) -> Result<(), SoloistError> {
        self.execute(SoloistCommand::SkipPrev).await
    }

    pub async fn seek(&mut self, position_ms: u64) -> Result<(), SoloistError> {
        self.execute(SoloistCommand::Seek { position_ms }).await
    }

    pub async fn set_volume(&mut self, volume: u8) -> Result<(), SoloistError> {
        self.execute(SoloistCommand::SetVolume {
            volume: volume.min(100),
        })
        .await
    }

    pub async fn set_shuffle(&mut self, enabled: bool) -> Result<(), SoloistError> {
        self.execute(SoloistCommand::SetShuffle { enabled }).await
    }

    pub async fn set_repeat_context(&mut self, enabled: bool) -> Result<(), SoloistError> {
        self.execute(SoloistCommand::SetRepeatContext { enabled })
            .await
    }

    pub async fn set_repeat_track(&mut self, enabled: bool) -> Result<(), SoloistError> {
        self.execute(SoloistCommand::SetRepeatTrack { enabled })
            .await
    }

    /// Repeat requires two coordinated commands for every mode.
    pub async fn set_repeat(&mut self, mode: RepeatMode) -> Result<(), SoloistError> {
        for command in SoloistCommand::repeat_sequence(mode) {
            self.execute(command).await?;
        }
        Ok(())
    }

    pub async fn add_to_queue(&mut self, track_uri: impl Into<String>) -> Result<(), SoloistError> {
        self.execute(SoloistCommand::AddToQueue {
            uri: track_uri.into(),
        })
        .await
    }

    pub async fn deactivate(&mut self) -> Result<(), SoloistError> {
        self.execute(SoloistCommand::Deactivate).await?;
        self.active = false;
        Ok(())
    }

    /// `limit = 0` requests the full queue (broadcasts cap at 10).
    pub async fn get_queue<L>(&mut self, limit: L) -> Result<QueueSnapshot, SoloistError>
    where
        L: Into<Option<u32>>,
    {
        let wait = self.command_timeout;
        self.send_command(&SoloistCommand::GetQueue {
            limit: limit.into(),
        })
        .await?;
        let deadline = Instant::now() + wait;
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(SoloistError::Timeout("get_queue".into()));
            }
            match self.next_event(remaining).await? {
                Some(Event::QueueChanged { previous, upcoming }) => {
                    return Ok(QueueSnapshot { previous, upcoming });
                }
                Some(Event::Error { message }) => return Err(SoloistError::Remote(message)),
                Some(_) => continue,
                None => return Err(SoloistError::Timeout("get_queue".into())),
            }
        }
    }

    pub async fn get_full_queue(&mut self) -> Result<QueueSnapshot, SoloistError> {
        self.get_queue(0u32).await
    }
}
