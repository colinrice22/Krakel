use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::client::SoloistError;
use crate::process::SoloistLaunch;
use crate::session::{launch_session, RunningSoloist};
use crate::updater::{
    update_soloist, UpdateError, UpdateHook, UpdateReason, VerifiedRelease, OFFICIAL_RELEASE_URL,
};

pub const BACKOFF_STEPS: [Duration; 4] = [
    Duration::from_secs(1),
    Duration::from_secs(2),
    Duration::from_secs(5),
    Duration::from_secs(15),
];
pub const MAX_RAPID_RETRIES: usize = 5;
pub const STABLE_UPTIME: Duration = Duration::from_secs(60);
pub const EXIT_CODE_EXPIRED: i32 = 10;
pub const FAULT_BANNER: &str = "SOLOIST // FAULT";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExitAction {
    Update(UpdateReason),
    Reconnect { delay: Duration, retry: usize },
    Fault { message: String },
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Backoff {
    rapid_retries: usize,
}

impl Backoff {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn rapid_retries(&self) -> usize {
        self.rapid_retries
    }

    pub fn reset(&mut self) {
        self.rapid_retries = 0;
    }

    /// Classify an exit and advance the reconnect schedule.
    pub fn plan(
        &mut self,
        code: Option<i32>,
        expiry_warning_days: Option<u32>,
        ran_for: Duration,
    ) -> ExitAction {
        if code == Some(EXIT_CODE_EXPIRED) {
            return ExitAction::Update(UpdateReason::ExitCode10);
        }
        if let Some(days) = expiry_warning_days.filter(|days| *days < 7) {
            return ExitAction::Update(UpdateReason::ExpiryWarning { days });
        }
        if ran_for >= STABLE_UPTIME {
            self.reset();
        }
        if self.rapid_retries >= MAX_RAPID_RETRIES {
            return ExitAction::Fault {
                message: format!(
                    "{FAULT_BANNER}: {} rapid Soloist exits (last code {code:?})",
                    self.rapid_retries
                ),
            };
        }
        let delay = BACKOFF_STEPS[self.rapid_retries.min(BACKOFF_STEPS.len() - 1)];
        self.rapid_retries += 1;
        ExitAction::Reconnect {
            delay,
            retry: self.rapid_retries,
        }
    }

    pub fn next(
        &mut self,
        code: Option<i32>,
        expiry_warning_days: Option<u32>,
        ran_for: Duration,
    ) -> ExitAction {
        self.plan(code, expiry_warning_days, ran_for)
    }
}

fn has_day_unit(rest: &str) -> bool {
    if rest.starts_with("day") {
        return true;
    }
    let mut chars = rest.chars();
    matches!(chars.next(), Some('d'))
        && chars
            .next()
            .map(|c| !c.is_ascii_alphabetic())
            .unwrap_or(true)
}

/// Extract days remaining from a Soloist stderr expiry warning; only <7 warns.
pub fn expiry_warning_days(line: &str) -> Option<u32> {
    let lower = line.to_ascii_lowercase();
    if !lower.contains("expir") {
        return None;
    }
    if lower.contains("expired") {
        return (lower.contains("build") || lower.contains("soloist") || lower.contains("warning"))
            .then_some(0);
    }
    let bytes = lower.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if !bytes[index].is_ascii_digit() {
            index += 1;
            continue;
        }
        let start = index;
        while index < bytes.len() && bytes[index].is_ascii_digit() {
            index += 1;
        }
        let Ok(days) = lower[start..index].parse::<u32>() else {
            continue;
        };
        let rest = lower[index..].trim_start_matches([' ', '\t', '-']);
        if has_day_unit(rest) && days < 7 {
            return Some(days);
        }
    }
    None
}

pub fn is_expiry_warning(line: &str) -> bool {
    expiry_warning_days(line).is_some()
}

pub fn stderr_update_reason(line: &str) -> Option<UpdateReason> {
    expiry_warning_days(line).map(|days| UpdateReason::ExpiryWarning { days })
}

pub struct Supervisor<H: UpdateHook> {
    pub launch: SoloistLaunch,
    pub hook: H,
    pub backoff: Backoff,
    pub release_url: String,
}

impl<H: UpdateHook> Supervisor<H> {
    pub fn new(launch: SoloistLaunch, hook: H) -> Self {
        Self {
            launch,
            hook,
            backoff: Backoff::new(),
            release_url: OFFICIAL_RELEASE_URL.to_string(),
        }
    }

    pub fn with_release_url(mut self, url: impl Into<String>) -> Self {
        self.release_url = url.into();
        self
    }

    pub fn install_dir(&self) -> PathBuf {
        self.launch
            .exe
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."))
    }

    pub fn on_exit(
        &mut self,
        code: Option<i32>,
        ran_for: Duration,
        expiry_warning_days: Option<u32>,
    ) -> ExitAction {
        self.backoff.plan(code, expiry_warning_days, ran_for)
    }

    pub async fn apply_update(
        &mut self,
        reason: UpdateReason,
    ) -> Result<(UpdateReason, VerifiedRelease), UpdateError> {
        let install_dir = self.install_dir();
        let release = update_soloist(&self.hook, &self.release_url, &install_dir).await?;
        self.backoff.reset();
        Ok((reason, release))
    }

    /// Classify an exit and invoke the updater when required.
    pub async fn handle_exit(
        &mut self,
        code: Option<i32>,
        ran_for: Duration,
        expiry_warning_days: Option<u32>,
    ) -> Result<(ExitAction, Option<VerifiedRelease>), UpdateError> {
        let action = self.on_exit(code, ran_for, expiry_warning_days);
        let release = match &action {
            ExitAction::Update(reason) => Some(self.apply_update(reason.clone()).await?.1),
            _ => None,
        };
        Ok((action, release))
    }

    /// React to stderr lines; an expiry warning triggers the updater hook.
    pub async fn handle_stderr_line(
        &mut self,
        line: &str,
    ) -> Result<Option<(UpdateReason, VerifiedRelease)>, UpdateError> {
        let Some(reason) = stderr_update_reason(line) else {
            return Ok(None);
        };
        self.apply_update(reason).await.map(Some)
    }

    pub async fn start_session(&self) -> Result<RunningSoloist, SoloistError> {
        launch_session(&self.launch).await
    }
}
