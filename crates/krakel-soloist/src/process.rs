use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use tokio::io::AsyncWriteExt;
use tokio::process::{Child, Command};
use tokio::time::sleep;

use crate::client::SoloistError;

pub const DEFAULT_DEVICE_NAME: &str = "Krakel PC";
pub const DEFAULT_WS_ADDR: &str = "127.0.0.1:0";
pub const STRICT_LOOPBACK_HOST: &str = "127.0.0.1";
pub const WS_POLL_INTERVAL: Duration = Duration::from_millis(50);
pub const WS_ENDPOINT_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, Clone)]
pub struct SoloistLaunch {
    pub exe: PathBuf,
    pub data_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub device_name: String,
    pub ws_addr: String,
    pub audio_device: Option<String>,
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
            audio_device: None,
        }
    }

    pub fn with_audio_device(mut self, device: impl Into<String>) -> Self {
        self.audio_device = Some(device.into());
        self
    }

    /// Long-form flags verified against Soloist 2.0.0.35 `--help`.
    pub fn args(&self) -> Vec<String> {
        let mut args = vec![
            "--device-name".to_string(),
            self.device_name.clone(),
            "--data-dir".to_string(),
            self.data_dir.display().to_string(),
            "--cache-dir".to_string(),
            self.cache_dir.display().to_string(),
            "--ws".to_string(),
            self.ws_addr.clone(),
        ];
        if let Some(device) = &self.audio_device {
            args.push("--audio-device".to_string());
            args.push(device.clone());
        }
        args
    }

    pub fn validate(&self) -> Result<(), SoloistError> {
        validate_loopback_ws_addr(&self.ws_addr)
    }
}

pub fn is_loopback_host(host: &str) -> bool {
    host.eq_ignore_ascii_case("localhost")
        || host
            .parse::<IpAddr>()
            .map(|addr| addr.is_loopback())
            .unwrap_or(false)
}

/// Soloist's WS API has no auth/TLS, so reject any non-loopback bind address.
pub fn validate_loopback_ws_addr(addr: &str) -> Result<(), SoloistError> {
    let (host, port) = addr
        .rsplit_once(':')
        .ok_or_else(|| SoloistError::Process(format!("invalid Soloist ws address: {addr}")))?;
    let host = host.trim_matches(['[', ']']);
    if !is_loopback_host(host) {
        return Err(SoloistError::Process(format!(
            "refusing non-loopback Soloist ws address: {addr}"
        )));
    }
    port.parse::<u16>().map_err(|_| {
        SoloistError::Process(format!("invalid Soloist ws port in address: {addr}"))
    })?;
    Ok(())
}

/// Remove stale endpoint files left behind by an abrupt Soloist exit.
pub fn clear_stale_endpoint(data_dir: &Path) -> std::io::Result<()> {
    for name in ["ws.addr", "ws.port", "soloist.pid"] {
        match std::fs::remove_file(data_dir.join(name)) {
            Ok(()) => {}
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => return Err(err),
        }
    }
    Ok(())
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

pub(crate) fn build_command(launch: &SoloistLaunch) -> Result<Command, SoloistError> {
    if !launch.exe.exists() {
        return Err(SoloistError::Process(format!(
            "Soloist executable not found: {}",
            launch.exe.display()
        )));
    }
    launch.validate()?;
    std::fs::create_dir_all(&launch.data_dir)?;
    std::fs::create_dir_all(&launch.cache_dir)?;
    clear_stale_endpoint(&launch.data_dir)?;
    let mut command = Command::new(&launch.exe);
    command
        .args(launch.args())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .kill_on_drop(true);
    Ok(command)
}

pub(crate) fn spawn_child(launch: &SoloistLaunch, stderr: Stdio) -> Result<Child, SoloistError> {
    let mut command = build_command(launch)?;
    command.stderr(stderr);
    Ok(command.spawn()?)
}

/// Spawn `soloist.exe` with the stored key (no `-k` flag) and loopback WS port 0.
pub async fn spawn_daemon(launch: &SoloistLaunch) -> Result<(Child, String), SoloistError> {
    let mut child = spawn_child(launch, Stdio::null())?;
    match wait_for_ws_url(&launch.data_dir, WS_ENDPOINT_TIMEOUT).await {
        Ok(url) => Ok((child, url)),
        Err(err) => {
            let _ = child.kill().await;
            Err(err)
        }
    }
}

/// Read `ws.addr`/`ws.port` from a Soloist data directory and enforce loopback.
pub fn read_ws_endpoint(data_dir: &Path) -> Option<(String, u16)> {
    let port = std::fs::read_to_string(data_dir.join("ws.port"))
        .ok()?
        .trim()
        .parse::<u16>()
        .ok()?;
    if port == 0 {
        return None;
    }
    let raw_addr = std::fs::read_to_string(data_dir.join("ws.addr")).ok();
    let trimmed = raw_addr.as_deref().map(str::trim).unwrap_or_default();
    if !trimmed.is_empty() {
        let host = trimmed
            .rsplit_once(':')
            .filter(|(_, maybe_port)| maybe_port.parse::<u16>().is_ok())
            .map(|(host, _)| host)
            .unwrap_or(trimmed);
        if !is_loopback_host(host.trim_matches(['[', ']'])) {
            return None;
        }
    }
    Some((STRICT_LOOPBACK_HOST.to_string(), port))
}

pub fn ws_url(addr: &str, port: u16) -> String {
    format!("ws://{addr}:{port}")
}

pub async fn wait_for_ws_url(data_dir: &Path, wait: Duration) -> Result<String, SoloistError> {
    let deadline = tokio::time::Instant::now() + wait;
    loop {
        if let Some((_, port)) = read_ws_endpoint(data_dir) {
            return Ok(ws_url(STRICT_LOOPBACK_HOST, port));
        }
        if tokio::time::Instant::now() >= deadline {
            return Err(SoloistError::Process(format!(
                "Timed out waiting for Soloist ws.port in {}",
                data_dir.display()
            )));
        }
        sleep(WS_POLL_INTERVAL).await;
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
        assert_eq!(launch.audio_device, None);
    }

    #[test]
    fn missing_endpoint_is_none() {
        let dir = std::env::temp_dir().join("krakel-soloist-test-missing");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(read_ws_endpoint(&dir).is_none());
    }

    #[test]
    fn launch_args_use_verified_long_flags() {
        let launch =
            SoloistLaunch::new("soloist.exe", "data", "cache").with_audio_device("wasapi-endpoint");
        let args = launch.args();
        assert!(args.windows(2).any(|w| w == ["--device-name", "Krakel PC"]));
        assert!(args.windows(2).any(|w| w == ["--data-dir", "data"]));
        assert!(args.windows(2).any(|w| w == ["--cache-dir", "cache"]));
        assert!(args.windows(2).any(|w| w == ["--ws", "127.0.0.1:0"]));
        assert!(args
            .windows(2)
            .any(|w| w == ["--audio-device", "wasapi-endpoint"]));
    }

    #[test]
    fn rejects_non_loopback_ws_addresses() {
        assert!(validate_loopback_ws_addr("127.0.0.1:0").is_ok());
        assert!(validate_loopback_ws_addr("[::1]:9000").is_ok());
        assert!(validate_loopback_ws_addr("0.0.0.0:8787").is_err());
        assert!(validate_loopback_ws_addr("192.168.1.5:8787").is_err());
        let mut launch = SoloistLaunch::new("soloist.exe", "data", "cache");
        launch.ws_addr = "0.0.0.0:0".into();
        assert!(launch.validate().is_err());
    }

    #[test]
    fn clears_stale_endpoint_and_rejects_foreign_ws_addr() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("ws.port"), "4567\n").unwrap();
        std::fs::write(dir.path().join("ws.addr"), "10.0.0.7\n").unwrap();
        assert!(read_ws_endpoint(dir.path()).is_none());

        std::fs::write(dir.path().join("ws.addr"), "127.0.0.1\n").unwrap();
        assert_eq!(
            read_ws_endpoint(dir.path()),
            Some(("127.0.0.1".into(), 4567))
        );
        clear_stale_endpoint(dir.path()).unwrap();
        assert!(read_ws_endpoint(dir.path()).is_none());
    }
}
