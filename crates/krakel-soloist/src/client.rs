use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use tokio::net::TcpStream;
use tokio::time::Instant;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

use crate::protocol::{Event, ProtocolError, SoloistCommand};

pub type SoloistSocket = WebSocketStream<MaybeTlsStream<TcpStream>>;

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
}

pub struct SoloistClient {
    socket: SoloistSocket,
}

impl SoloistClient {
    pub async fn connect(url: &str) -> Result<Self, SoloistError> {
        let (socket, _response) = connect_async(url).await?;
        Ok(Self { socket })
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
                    return Ok(Some(Event::from_json(text.as_str())?));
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
}
