//! Per-process WASAPI loopback meter state for the `soloist.exe` visualizer.
//! Live capture sits behind [`LoopbackBackendFactory`] and is torn down unless
//! enabled, UI active, and target running (~0% idle CPU when closed to tray).

pub const SOLOIST_PROCESS: &str = "soloist.exe";
pub const DEFAULT_RELEASE_FACTOR: f32 = 0.85;
pub const DEFAULT_MAX_FAILURES: u32 = 3;

/// Errors surfaced by loopback backends and the platform factory.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LoopbackError {
    #[error("wasapi loopback is unsupported on this platform")]
    UnsupportedPlatform,
    #[error("wasapi loopback backend unavailable: {0}")]
    BackendUnavailable(String),
    #[error("target process `{0}` is not running")]
    TargetNotRunning(String),
    #[error("wasapi loopback read failed: {0}")]
    ReadFailed(String),
}

impl LoopbackError {
    fn is_fatal(&self) -> bool {
        matches!(
            self,
            Self::UnsupportedPlatform | Self::BackendUnavailable(_) | Self::TargetNotRunning(_)
        )
    }
}

/// Inputs that gate live loopback capture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LoopbackInputs {
    pub enabled: bool,
    pub ui_active: bool,
    pub target_running: bool,
}

/// Lightweight lifecycle mode; `Active` is the only mode holding a backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoopbackMode {
    Disabled,
    WaitingForUi,
    WaitingForTarget,
    Active,
    Retrying,
    Unsupported,
}

/// A smoothed visualizer frame with values clamped to `0.0..=1.0`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MeterFrame {
    pub peak: f32,
    pub level: f32,
}

/// Deterministic peak/level envelope follower with instantaneous attack.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MeterSmoother {
    level: f32,
    peak: f32,
    release: f32,
}

impl MeterSmoother {
    pub fn new(release_factor: f32) -> Self {
        let release = if release_factor.is_finite() {
            release_factor.clamp(0.0, 0.999)
        } else {
            0.0
        };
        Self {
            level: 0.0,
            peak: 0.0,
            release,
        }
    }

    pub fn push(&mut self, raw: f32) -> MeterFrame {
        let raw = if raw.is_finite() {
            raw.clamp(0.0, 1.0)
        } else {
            0.0
        };
        if raw >= self.level {
            self.level = raw;
        } else {
            self.level = raw + (self.level - raw) * self.release;
        }
        if raw >= self.peak {
            self.peak = raw;
        } else {
            self.peak = (self.peak * self.release).max(raw);
        }
        MeterFrame {
            peak: self.peak,
            level: self.level,
        }
    }

    pub fn reset(&mut self) {
        self.level = 0.0;
        self.peak = 0.0;
    }

    pub fn frame(&self) -> MeterFrame {
        MeterFrame {
            peak: self.peak,
            level: self.level,
        }
    }
}

/// Pluggable capture backend; a live implementation reads one peak sample.
pub trait LoopbackBackend {
    fn read_peak(&mut self) -> Result<f32, LoopbackError>;
    fn stop(&mut self);
}

/// Creates a backend for a target image name.
pub trait LoopbackBackendFactory {
    fn open(&mut self, target: &str) -> Result<Box<dyn LoopbackBackend>, LoopbackError>;
}

/// Safe platform factory; degrades cleanly to `Unsupported` without raw COM.
#[derive(Debug, Default)]
pub struct PlatformLoopbackFactory;

impl LoopbackBackendFactory for PlatformLoopbackFactory {
    fn open(&mut self, target: &str) -> Result<Box<dyn LoopbackBackend>, LoopbackError> {
        let target = target.trim();
        if target.is_empty() {
            return Err(LoopbackError::TargetNotRunning(String::new()));
        }
        if !cfg!(windows) {
            return Err(LoopbackError::UnsupportedPlatform);
        }
        Err(LoopbackError::BackendUnavailable(format!(
            "process loopback for {target} is not available in the safe build"
        )))
    }
}

/// Owns loopback lifecycle, backend teardown, smoothing, and failure handling.
pub struct LoopbackController {
    mode: LoopbackMode,
    backend: Option<Box<dyn LoopbackBackend>>,
    smoother: MeterSmoother,
    failures: u32,
    max_failures: u32,
    unsupported: bool,
}

impl LoopbackController {
    pub fn new() -> Self {
        Self::with_release_factor(DEFAULT_RELEASE_FACTOR)
    }

    pub fn with_release_factor(release_factor: f32) -> Self {
        Self {
            mode: LoopbackMode::Disabled,
            backend: None,
            smoother: MeterSmoother::new(release_factor),
            failures: 0,
            max_failures: DEFAULT_MAX_FAILURES,
            unsupported: false,
        }
    }

    pub fn mode(&self) -> LoopbackMode {
        self.mode
    }

    pub fn is_capturing(&self) -> bool {
        self.mode == LoopbackMode::Active && self.backend.is_some()
    }

    pub fn smoother(&self) -> &MeterSmoother {
        &self.smoother
    }

    /// Advance the state machine and acquire or release the capture backend.
    pub fn update(
        &mut self,
        inputs: LoopbackInputs,
        factory: &mut dyn LoopbackBackendFactory,
    ) -> LoopbackMode {
        if !inputs.enabled {
            self.teardown();
            self.unsupported = false;
            self.failures = 0;
            self.mode = LoopbackMode::Disabled;
            return self.mode;
        }
        if self.unsupported {
            self.teardown();
            self.mode = LoopbackMode::Unsupported;
            return self.mode;
        }
        if !inputs.ui_active {
            self.teardown();
            self.mode = LoopbackMode::WaitingForUi;
            return self.mode;
        }
        if !inputs.target_running {
            self.teardown();
            self.mode = LoopbackMode::WaitingForTarget;
            return self.mode;
        }
        if self.backend.is_some() {
            self.mode = LoopbackMode::Active;
            return self.mode;
        }
        match factory.open(SOLOIST_PROCESS) {
            Ok(backend) => {
                self.backend = Some(backend);
                self.mode = LoopbackMode::Active;
            }
            Err(err) => self.record_error(&err),
        }
        self.mode
    }

    /// Suspend capture immediately (for example when the window closes to tray).
    pub fn suspend(&mut self) {
        self.teardown();
        if matches!(self.mode, LoopbackMode::Active | LoopbackMode::Retrying) {
            self.mode = LoopbackMode::WaitingForUi;
        }
    }

    /// Read one smoothed frame; returns `None` when no backend is active.
    pub fn poll_peak(&mut self) -> Option<MeterFrame> {
        let result = {
            let backend = self.backend.as_mut()?;
            backend.read_peak()
        };
        match result {
            Ok(raw) => {
                self.failures = 0;
                Some(self.smoother.push(raw))
            }
            Err(err) => {
                self.teardown();
                self.record_error(&err);
                None
            }
        }
    }

    fn record_error(&mut self, err: &LoopbackError) {
        if err.is_fatal() {
            self.unsupported = true;
            self.mode = LoopbackMode::Unsupported;
            return;
        }
        self.failures = self.failures.saturating_add(1);
        if self.failures >= self.max_failures {
            self.unsupported = true;
            self.mode = LoopbackMode::Unsupported;
        } else {
            self.mode = LoopbackMode::Retrying;
        }
    }

    fn teardown(&mut self) {
        if let Some(mut backend) = self.backend.take() {
            backend.stop();
        }
        self.smoother.reset();
    }
}

impl Default for LoopbackController {
    fn default() -> Self {
        Self::new()
    }
}

/// Parses `tasklist /FO CSV /NH` output into lowercase image names.
pub fn parse_tasklist_processes(output: &str) -> Vec<String> {
    let mut processes = Vec::new();
    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.to_ascii_uppercase().starts_with("INFO:") {
            continue;
        }
        let first = trimmed
            .split(',')
            .next()
            .unwrap_or("")
            .trim()
            .trim_matches('"')
            .to_ascii_lowercase();
        if first.ends_with(".exe") && !processes.contains(&first) {
            processes.push(first);
        }
    }
    processes
}

pub fn tasklist_contains_process(output: &str, target: &str) -> bool {
    let target = target.trim().to_ascii_lowercase();
    if target.is_empty() {
        return false;
    }
    parse_tasklist_processes(output)
        .iter()
        .any(|name| name == &target)
}

/// Safe process presence check via `tasklist`; false off Windows or on failure.
pub fn windows_process_running(target: &str) -> bool {
    let name = target.trim();
    if name.is_empty() {
        return false;
    }
    #[cfg(windows)]
    {
        let filter = format!("IMAGENAME eq {name}");
        let output = std::process::Command::new("tasklist")
            .args(["/FI", &filter, "/NH", "/FO", "CSV"])
            .output();
        match output {
            Ok(out) => {
                let text = String::from_utf8_lossy(&out.stdout);
                tasklist_contains_process(&text, name)
            }
            Err(_) => false,
        }
    }
    #[cfg(not(windows))]
    {
        let _ = name;
        false
    }
}

pub fn soloist_process_running() -> bool {
    windows_process_running(SOLOIST_PROCESS)
}

#[cfg(test)]
#[path = "wasapi_tests.rs"]
mod tests;
