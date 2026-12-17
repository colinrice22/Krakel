use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use tokio::io::AsyncWriteExt;
use tokio::process::{Child, Command};
use tokio::time::sleep;

use crate::client::SoloistError;

pub const DEFAULT_DEVICE_NAME: &str = "Krakel PC";
pub const DEFAULT_WS_ADDR: &str = "127.0.0.1:0";

#[derive(Debug, Clone)]
pub struct SoloistLaunch {
    pub exe: PathBuf,
    pub data_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub device_name: String,
    pub ws_addr: String,
}

impl SoloistLaunch {
    pub fn new(
        exe: impl Into<PathBuf>,
        data_dir: impl Into<PathBuf>,
        cache_dir: impl Into<PathBuf>,
    ) -> Self {
        Self {
            exe: exe.into(),
            data_dir: data_dir.into(),
            cache_dir: cache_dir.into(),
            device_name: DEFAULT_DEVICE_NAME.to_string(),
            ws_addr: DEFAULT_WS_ADDR.to_string(),
        }
    }
}

/// Save the Soloist API key through `setup-api-key` stdin so it never shows up
/// in the process command line.
pub async fn store_api_key(exe: &Path, data_dir: &Path, api_key: &str) -> Result<(), SoloistError> {
    if api_key.trim().is_empty() {
        return Err(SoloistError::Process(
            "Refusing to store an empty API key".into(),
        ));
    }
    if !exe.exists() {
        return Err(SoloistError::Process(format!(
            "Soloist executable not found: {}",
            exe.display()
        )));
    }
    std::fs::create_dir_all(data_dir)?;
    let mut child = Command::new(exe)
        .arg("setup-api-key")
        .arg("--data-dir")
        .arg(data_dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(api_key.trim().as_bytes()).await?;
        stdin.write_all(b"\n").await?;
        stdin.shutdown().await?;
    }
    let status = tokio::time::timeout(Duration::from_secs(15), child.wait())
        .await
        .map_err(|_| SoloistError::Process("soloist setup-api-key timed out".into()))??;
    if !status.success() {
        return Err(SoloistError::Process(format!(
            "soloist setup-api-key exited with {status}"
        )));
    }
    Ok(())
}

/// Spawn `soloist.exe` with the stored key (no `-k` flag) and loopback WS port 0.
pub async fn spawn_daemon(launch: &SoloistLaunch) -> Result<(Child, String), SoloistError> {
    if !launch.exe.exists() {
        return Err(SoloistError::Process(format!(
            "Soloist executable not found: {}",
            launch.exe.display()
        )));
    }
    std::fs::create_dir_all(&launch.data_dir)?;
    std::fs::create_dir_all(&launch.cache_dir)?;
    for name in ["ws.port", "ws.addr", "soloist.pid"] {
        let _ = std::fs::remove_file(launch.data_dir.join(name));
    }
    let child = Command::new(&launch.exe)
        .arg("-n")
        .arg(&launch.device_name)
        .arg("-w")
        .arg(&launch.ws_addr)
        .arg("-D")
        .arg(&launch.data_dir)
        .arg("-C")
        .arg(&launch.cache_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()?;
    let url = wait_for_ws_url(&launch.data_dir, Duration::from_secs(20)).await?;
    Ok((child, url))
}

/// Read `ws.addr`/`ws.port` from a Soloist data directory.
pub fn read_ws_endpoint(data_dir: &Path) -> Option<(String, u16)> {
    let port = std::fs::read_to_string(data_dir.join("ws.port"))
        .ok()?
        .trim()
        .parse::<u16>()
        .ok()?;
    let addr = std::fs::read_to_string(data_dir.join("ws.addr"))
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "127.0.0.1".to_string());
    Some((addr, port))
}

pub fn ws_url(addr: &str, port: u16) -> String {
    format!("ws://{addr}:{port}")
}

async fn wait_for_ws_url(data_dir: &Path, wait: Duration) -> Result<String, SoloistError> {
    let deadline = tokio::time::Instant::now() + wait;
    loop {
        if let Some((addr, port)) = read_ws_endpoint(data_dir) {
            return Ok(ws_url(&addr, port));
        }
        if tokio::time::Instant::now() >= deadline {
            return Err(SoloistError::Process(format!(
                "Timed out waiting for Soloist ws.port in {}",
                data_dir.display()
            )));
        }
        sleep(Duration::from_millis(100)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_loopback_ws_url() {
        assert_eq!(ws_url("127.0.0.1", 4567), "ws://127.0.0.1:4567");
        let launch = SoloistLaunch::new("soloist.exe", "data", "cache");
        assert_eq!(launch.device_name, "Krakel PC");
        assert_eq!(launch.ws_addr, "127.0.0.1:0");
    }

    #[test]
    fn missing_endpoint_is_none() {
        let dir = std::env::temp_dir().join("krakel-soloist-test-missing");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(read_ws_endpoint(&dir).is_none());
    }
}
