use std::process::Stdio;
use std::time::{Duration, Instant};

use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, ChildStderr};
use tokio::sync::mpsc;

use crate::client::{SoloistClient, SoloistError};
use crate::process::{self, SoloistLaunch, WS_ENDPOINT_TIMEOUT};
use crate::supervisor::expiry_warning_days;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExitReport {
    pub code: Option<i32>,
    pub ran_for: Duration,
    pub expiry_warning_days: Option<u32>,
}

#[derive(Debug)]
pub enum SessionEvent {
    Stderr(String),
    Exited(ExitReport),
}

pub struct RunningSoloist {
    pub child: Child,
    pub client: SoloistClient,
    pub url: String,
    stderr: Option<mpsc::Receiver<String>>,
    started: Instant,
}

fn spawn_stderr_reader(stderr: ChildStderr) -> mpsc::Receiver<String> {
    let (tx, rx) = mpsc::channel(32);
    tokio::spawn(async move {
        let mut lines = BufReader::new(stderr).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            if tx.send(line).await.is_err() {
                break;
            }
        }
    });
    rx
}

/// Spawn Soloist with piped stderr, wait for its loopback endpoint, then connect.
pub async fn launch_session(launch: &SoloistLaunch) -> Result<RunningSoloist, SoloistError> {
    let started = Instant::now();
    let mut child = process::spawn_child(launch, Stdio::piped())?;
    let stderr = child.stderr.take().map(spawn_stderr_reader);
    let url = match process::wait_for_ws_url(&launch.data_dir, WS_ENDPOINT_TIMEOUT).await {
        Ok(url) => url,
        Err(err) => {
            let _ = child.kill().await;
            return Err(err);
        }
    };
    let client = match SoloistClient::connect(&url).await {
        Ok(client) => client,
        Err(err) => {
            let _ = child.kill().await;
            return Err(err);
        }
    };
    Ok(RunningSoloist {
        child,
        client,
        url,
        stderr,
        started,
    })
}

impl RunningSoloist {
    pub async fn next_event(&mut self) -> SessionEvent {
        let mut stderr = self.stderr.take();
        if let Some(rx) = stderr.as_mut() {
            tokio::select! {
                status = self.child.wait() => {
                    self.stderr = stderr;
                    return SessionEvent::Exited(ExitReport {
                        code: status.ok().and_then(|value| value.code()),
                        ran_for: self.started.elapsed(),
                        expiry_warning_days: None,
                    });
                }
                line = rx.recv() => {
                    if let Some(line) = line {
                        self.stderr = stderr;
                        return SessionEvent::Stderr(line);
                    }
                }
            }
        }
        let status = self.child.wait().await;
        SessionEvent::Exited(ExitReport {
            code: status.ok().and_then(|value| value.code()),
            ran_for: self.started.elapsed(),
            expiry_warning_days: None,
        })
    }

    pub async fn wait_for_exit(&mut self) -> ExitReport {
        let mut warning: Option<u32> = None;
        loop {
            match self.next_event().await {
                SessionEvent::Stderr(line) => {
                    if let Some(days) = expiry_warning_days(&line) {
                        warning = Some(warning.map_or(days, |prev| prev.min(days)));
                    }
                }
                SessionEvent::Exited(mut report) => {
                    report.expiry_warning_days = report.expiry_warning_days.or(warning);
                    return report;
                }
            }
        }
    }
}
