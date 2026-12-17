use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use krakel_model::RepeatMode;
use krakel_soloist::{Event, SoloistClient, SoloistCommand, SoloistError};
use serde_json::{json, Value};
use tokio::net::TcpListener;
use tokio_tungstenite::accept_async;
use tokio_tungstenite::tungstenite::protocol::Message as WsMessage;

async fn spawn_mock<F>(
    initial: Vec<String>,
    mut handler: F,
) -> (String, Arc<Mutex<Vec<Value>>>, tokio::task::JoinHandle<()>)
where
    F: FnMut(Value) -> Vec<String> + Send + 'static,
{
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let received = Arc::new(Mutex::new(Vec::new()));
    let recorded = received.clone();
    let handle = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        let mut socket = accept_async(stream).await.unwrap();
        for message in initial {
            socket.send(WsMessage::Text(message.into())).await.unwrap();
        }
        while let Some(Ok(message)) = socket.next().await {
            if let WsMessage::Text(text) = message {
                let value: Value = serde_json::from_str(text.as_str()).unwrap();
                recorded.lock().unwrap().push(value.clone());
                for response in handler(value) {
                    socket.send(WsMessage::Text(response.into())).await.unwrap();
                }
            }
        }
    });
    (format!("ws://{addr}"), received, handle)
}

fn reply(value: &Value) -> Vec<String> {
    let name = value["command"].as_str().unwrap_or_default();
    vec![format!(r#"{{"type":"command_result","command":"{name}"}}"#)]
}

#[tokio::test]
async fn activates_and_waits_for_ack_before_play() {
    let (url, received, _handle) = spawn_mock(vec![], |value| {
        let name = value["command"].as_str().unwrap_or_default();
        if name == "activate" || name == "play" {
            reply(&value)
        } else {
            vec![]
        }
    })
    .await;
    let mut client = SoloistClient::connect(&url).await.unwrap();
    client.set_command_timeout(Duration::from_secs(2));
    client.play(Some("spotify:track:1".into())).await.unwrap();
    let commands: Vec<String> = received
        .lock()
        .unwrap()
        .iter()
        .map(|value| value["command"].as_str().unwrap_or_default().to_string())
        .collect();
    assert_eq!(commands, vec!["activate", "play"]);
    assert!(client.is_active());
}

#[tokio::test]
async fn error_event_surfaces_without_dropping_socket() {
    let (url, received, _handle) = spawn_mock(vec![], |value| {
        if value["command"] == "pause" {
            vec![r#"{"type":"error","message":"pause rejected"}"#.to_string()]
        } else {
            reply(&value)
        }
    })
    .await;
    let mut client = SoloistClient::connect(&url).await.unwrap();
    client.set_command_timeout(Duration::from_secs(2));
    let err = client.pause().await.unwrap_err();
    assert!(matches!(err, SoloistError::Remote(message) if message == "pause rejected"));
    assert_eq!(client.last_error(), Some("pause rejected"));
    client.skip_next().await.unwrap();
    assert_eq!(received.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn controls_stop_repeat_and_full_queue() {
    let (url, received, _handle) = spawn_mock(vec![], |value| {
        let mut responses = reply(&value);
        if value["command"] == "get_queue" {
            responses.push(
                r#"{"type":"queue_changed","previous":[],"upcoming":[{"uid":"spotify:track:2","source":"context"}]}"#
                    .to_string(),
            );
        }
        responses
    })
    .await;
    let mut client = SoloistClient::connect(&url).await.unwrap();
    client.set_command_timeout(Duration::from_secs(2));
    client.stop().await.unwrap();
    client.set_repeat(RepeatMode::Track).await.unwrap();
    let queue = client.get_full_queue().await.unwrap();
    assert_eq!(queue.upcoming.len(), 1);
    assert_eq!(queue.upcoming[0].uid, "spotify:track:2");

    let sent = received.lock().unwrap().clone();
    assert_eq!(sent[0], json!({"type":"command","command":"pause"}));
    assert_eq!(
        sent[1],
        json!({"type":"command","command":"seek","position_ms":0})
    );
    assert_eq!(
        sent[2],
        json!({"type":"command","command":"set_repeat_context","enabled":false})
    );
    assert_eq!(
        sent[3],
        json!({"type":"command","command":"set_repeat_track","enabled":true})
    );
    assert_eq!(
        sent[4],
        json!({"type":"command","command":"get_queue","limit":0})
    );
}

#[tokio::test]
async fn position_sync_carries_local_monotonic_instant() {
    let initial = vec![
        r#"{"type":"position_sync","position":{"position_ms":1234,"timestamp_ms":1,"speed":1.0}}"#
            .to_string(),
    ];
    let (url, _received, _handle) = spawn_mock(initial, |_| vec![]).await;
    let mut client = SoloistClient::connect(&url).await.unwrap();
    let start = Instant::now();
    let event = client
        .wait_for(Duration::from_secs(2), |event| {
            matches!(event, Event::PositionSync { .. })
        })
        .await
        .unwrap()
        .unwrap();
    match event {
        Event::PositionSync {
            position,
            received_at,
        } => {
            assert_eq!(position.position_ms, 1234);
            assert!(received_at >= start);
            assert!(received_at <= Instant::now());
        }
        other => panic!("unexpected event: {other:?}"),
    }
}

#[tokio::test]
async fn raw_command_and_volume_clamp() {
    let (url, received, _handle) = spawn_mock(vec![], |value| reply(&value)).await;
    let mut client = SoloistClient::connect(&url).await.unwrap();
    client.set_command_timeout(Duration::from_secs(2));
    client.set_volume(200).await.unwrap();
    client
        .send_command(&SoloistCommand::GetState)
        .await
        .unwrap();
    client
        .wait_for(
            Duration::from_secs(2),
            |event| matches!(event, Event::CommandResult { command } if command == "get_state"),
        )
        .await
        .unwrap()
        .unwrap();
    let sent = received.lock().unwrap().clone();
    assert_eq!(sent[0]["command"], "set_volume");
    assert_eq!(sent[0]["volume"], 100);
    assert_eq!(sent[1]["command"], "get_state");
}
