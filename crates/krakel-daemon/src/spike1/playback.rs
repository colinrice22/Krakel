use std::time::Duration;

use anyhow::{bail, Result};

use krakel_os::paths::KrakelPaths;
use krakel_soloist::client::SoloistClient;
use krakel_soloist::process::{self, SoloistLaunch};
use krakel_soloist::protocol::{Event, SoloistCommand};

use crate::spike1::web_checks::WebReport;

const PAIR_TIMEOUT: Duration = Duration::from_secs(600);

enum CollectionProbe {
    Accepted,
    Rejected(String),
    Timeout,
}

pub async fn run(paths: &KrakelPaths, soloist_key: &str, web: &WebReport) -> Result<Vec<String>> {
    println!("== Spotify Soloist 2.0 ==");
    process::store_api_key(&paths.soloist_exe(), &paths.soloist_data_dir(), soloist_key).await?;
    println!("PASS stored Soloist API key through setup-api-key stdin (not in argv)");

    let launch = SoloistLaunch::new(
        paths.soloist_exe(),
        paths.soloist_data_dir(),
        paths.soloist_cache_dir(),
    );
    let (mut child, url) = process::spawn_daemon(&launch).await?;
    println!("PASS Soloist WS listening at {url} (device name: Krakel PC)");

    let result = session(&url, web).await;
    let _ = child.kill().await;
    let _ = child.wait().await;
    result
}

async fn session(url: &str, web: &WebReport) -> Result<Vec<String>> {
    let mut failures = Vec::new();
    let mut client = SoloistClient::connect(url).await?;

    let auth = client
        .wait_for(Duration::from_secs(10), |event| {
            matches!(event, Event::AuthState { .. })
        })
        .await?;
    let logged_in = match auth {
        Some(Event::AuthState { logged_in, .. }) => logged_in,
        _ => bail!("Soloist did not send auth_state after connect"),
    };
    if logged_in {
        println!("PASS Soloist auth_state -> already logged in");
    } else {
        println!(
            "ACTION: In the Spotify app, open the device picker and select `Krakel PC` to pair. Waiting up to {}s...",
            PAIR_TIMEOUT.as_secs()
        );
        let paired = client
            .wait_for(PAIR_TIMEOUT, |event| {
                matches!(
                    event,
                    Event::AuthState {
                        logged_in: true,
                        ..
                    }
                )
            })
            .await?;
        if paired.is_none() {
            bail!("timed out waiting for Spotify Connect pairing on `Krakel PC`");
        }
        println!("PASS Soloist paired as `Krakel PC`");
    }

    client.send_command(&SoloistCommand::GetState).await?;
    if let Some(Event::PlaybackState(state)) = client
        .wait_for(Duration::from_secs(5), |event| {
            matches!(event, Event::PlaybackState(_))
        })
        .await?
    {
        println!(
            "PASS get_state -> status={} volume={} active={}",
            state.status, state.volume, state.is_active
        );
    } else {
        println!("INFO get_state returned no snapshot yet");
    }

    client.send_command(&SoloistCommand::Activate).await?;
    let _ = client
        .wait_for(Duration::from_secs(5), |event| match event {
            Event::CommandResult { command } if command == "activate" => true,
            Event::DeviceChanged {
                is_active: true, ..
            } => true,
            Event::PlaybackState(state) if state.is_active => true,
            Event::Error { message } => {
                println!("INFO Soloist activate error: {message}");
                true
            }
            _ => false,
        })
        .await?;
    if let Some(uri) = web.sample_track_uri.as_deref() {
        println!("ACTION: Playing search test track through Soloist (audio should be audible)...");
        client
            .send_command(&SoloistCommand::Play {
                uri: Some(uri.to_string()),
            })
            .await?;
        if wait_playing(&mut client, Duration::from_secs(15)).await? {
            tokio::time::sleep(Duration::from_secs(2)).await;
            client.send_command(&SoloistCommand::GetState).await?;
            match client
                .wait_for(Duration::from_secs(5), |event| {
                    matches!(event, Event::PlaybackState(_))
                })
                .await?
            {
                Some(Event::PlaybackState(state)) => {
                    if state.status == "playing" && state.position.speed > 0.0 {
                        println!(
                            "PASS audio playback -> status=playing position={}ms speed={}",
                            state.position.position_ms, state.position.speed
                        );
                    } else {
                        failures.push(format!(
                            "audio playback state was status={} speed={}",
                            state.status, state.position.speed
                        ));
                        println!(
                            "FAIL audio playback -> status={} speed={}",
                            state.status, state.position.speed
                        );
                    }
                }
                _ => failures.push("could not read playback_state after playback".to_string()),
            }
        } else {
            failures.push("Soloist did not report playing for search test track".to_string());
            println!("FAIL audio playback -> Soloist never reported status=playing");
        }
    } else {
        println!("SKIP audio test track (search returned no track URI)");
    }

    println!(
        "ACTION: Trying Liked Songs collection URI from /me id ({})...",
        web.collection_uri
    );
    client
        .send_command(&SoloistCommand::Play {
            uri: Some(web.collection_uri.clone()),
        })
        .await?;
    match probe_collection(&mut client, Duration::from_secs(8)).await? {
        CollectionProbe::Accepted => {
            println!("PASS Liked Songs collection URI accepted by Soloist");
            let _ = client.send_command(&SoloistCommand::GetState).await;
            if let Some(Event::PlaybackState(state)) = client
                .wait_for(Duration::from_secs(3), |event| {
                    matches!(event, Event::PlaybackState(_))
                })
                .await?
            {
                println!(
                    "INFO collection state -> status={} context={}",
                    state.status,
                    state
                        .context
                        .as_ref()
                        .map(|context| context.uri.as_str())
                        .unwrap_or("none")
                );
            }
        }
        CollectionProbe::Rejected(message) => {
            println!("FAIL Liked Songs collection URI rejected: {message}");
            failures.push(format!("Liked Songs collection URI rejected: {message}"));
            try_uri_batch(&mut client, web, &mut failures).await?;
        }
        CollectionProbe::Timeout => {
            println!("FAIL Liked Songs collection URI timed out without command_result");
            failures.push("Liked Songs collection URI timed out".to_string());
            try_uri_batch(&mut client, web, &mut failures).await?;
        }
    }

    let _ = client.send_command(&SoloistCommand::Pause).await;
    Ok(failures)
}

async fn wait_playing(client: &mut SoloistClient, wait: Duration) -> Result<bool> {
    let event = client
        .wait_for(wait, |event| match event {
            Event::PlaybackState(state) => state.status == "playing",
            Event::PlaybackChanged { status } => status == "playing",
            Event::Error { message } => {
                println!("INFO Soloist error event: {message}");
                true
            }
            _ => false,
        })
        .await?;
    Ok(matches!(
        event,
        Some(Event::PlaybackState(_)) | Some(Event::PlaybackChanged { .. })
    ))
}

async fn probe_collection(client: &mut SoloistClient, wait: Duration) -> Result<CollectionProbe> {
    let deadline = tokio::time::Instant::now() + wait;
    let mut accepted = false;
    loop {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            return Ok(if accepted {
                CollectionProbe::Accepted
            } else {
                CollectionProbe::Timeout
            });
        }
        match client.next_event(remaining).await? {
            Some(Event::Error { message }) => return Ok(CollectionProbe::Rejected(message)),
            Some(Event::CommandResult { command }) if command == "play" => {
                accepted = true;
            }
            Some(Event::PlaybackState(state))
                if state
                    .context
                    .as_ref()
                    .map(|context| context.uri.contains(":collection"))
                    .unwrap_or(false) =>
            {
                return Ok(CollectionProbe::Accepted);
            }
            Some(Event::PlaybackChanged { status }) if status == "playing" => {
                return Ok(CollectionProbe::Accepted);
            }
            Some(_) => continue,
            None => {
                return Ok(if accepted {
                    CollectionProbe::Accepted
                } else {
                    CollectionProbe::Timeout
                });
            }
        }
    }
}

async fn try_uri_batch(
    client: &mut SoloistClient,
    web: &WebReport,
    failures: &mut Vec<String>,
) -> Result<()> {
    if web.liked_uris.is_empty() {
        println!("SKIP Liked Songs URI batch (no liked track URIs available from Web API)");
        return Ok(());
    }
    println!(
        "ACTION: Falling back to URI batch play + add_to_queue with {} liked track(s)...",
        web.liked_uris.len()
    );
    client
        .send_command(&SoloistCommand::Play {
            uri: Some(web.liked_uris[0].clone()),
        })
        .await?;
    for uri in web.liked_uris.iter().skip(1).take(4) {
        client
            .send_command(&SoloistCommand::AddToQueue { uri: uri.clone() })
            .await?;
    }
    tokio::time::sleep(Duration::from_secs(3)).await;
    if wait_playing(client, Duration::from_secs(10)).await? {
        println!("PASS Liked Songs URI batch playback accepted");
        Ok(())
    } else {
        failures.push("Liked Songs URI batch did not start playback".to_string());
        println!("FAIL Liked Songs URI batch did not start playback");
        Ok(())
    }
}
