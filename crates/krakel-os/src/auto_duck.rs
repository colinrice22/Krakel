//! Smart Auto-Duck / Auto-Pause state machine for trigger applications.
//!
//! The controller is clock-injected and fully deterministic: trigger apps must
//! stay active for `hold_ms` before music ducks or pauses, and must stay gone
//! for `release_ms` before full volume and playback resume.

pub const DEFAULT_DUCK_PERCENT: u8 = 18;
pub const DEFAULT_HOLD_MS: u64 = 400;
pub const DEFAULT_RELEASE_MS: u64 = 1200;

/// Action applied while a trigger app is considered active.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DuckAction {
    Duck { level_percent: u8 },
    Pause,
}

impl Default for DuckAction {
    fn default() -> Self {
        Self::Duck {
            level_percent: DEFAULT_DUCK_PERCENT,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DuckConfig {
    pub enabled: bool,
    pub trigger_apps: Vec<String>,
    pub action: DuckAction,
    pub hold_ms: u64,
    pub release_ms: u64,
}

impl Default for DuckConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            trigger_apps: Vec::new(),
            action: DuckAction::default(),
            hold_ms: DEFAULT_HOLD_MS,
            release_ms: DEFAULT_RELEASE_MS,
        }
    }
}

impl DuckConfig {
    /// Builds an enabled config from `AppConfig::auto_duck_apps`.
    pub fn from_app_names(apps: &[String]) -> Self {
        let trigger_apps = apps.to_vec();
        let enabled = !trigger_apps.iter().all(|app| {
            let name = normalize_app_name(app);
            name.is_empty() || is_ignored_app(&name)
        });
        Self {
            enabled,
            trigger_apps,
            ..Self::default()
        }
    }

    pub fn with_action(mut self, action: DuckAction) -> Self {
        self.action = action;
        self
    }

    /// Normalized, de-duplicated trigger list excluding Krakel/Soloist itself.
    pub fn normalized_triggers(&self) -> Vec<String> {
        let mut triggers = Vec::new();
        for app in &self.trigger_apps {
            let name = normalize_app_name(app);
            if !name.is_empty() && !is_ignored_app(&name) && !triggers.contains(&name) {
                triggers.push(name);
            }
        }
        triggers
    }
}

/// Lifecycle phase; `Engaged` and `Releasing` both keep the action active.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DuckPhase {
    Idle,
    Holding,
    Engaged,
    Releasing,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DuckStatus {
    pub phase: DuckPhase,
    pub action: Option<DuckAction>,
    pub matched_process: Option<String>,
}

/// Normalizes an image name to a lowercase basename ending in `.exe`.
pub fn normalize_app_name(name: &str) -> String {
    let trimmed = name.trim().trim_matches('"').trim();
    let base = trimmed.rsplit(['/', '\\']).next().unwrap_or(trimmed).trim();
    let lower = base.to_ascii_lowercase();
    if lower.is_empty() || lower.ends_with(".exe") {
        lower
    } else {
        format!("{lower}.exe")
    }
}

pub fn is_ignored_app(name: &str) -> bool {
    matches!(
        normalize_app_name(name).as_str(),
        "krakel.exe" | "soloist.exe"
    )
}

pub fn ducked_volume(base_volume: u8, level_percent: u8) -> u8 {
    let base = u16::from(base_volume.min(100));
    let level = u16::from(level_percent.min(100));
    ((base * level) / 100) as u8
}

pub struct AutoDuckController {
    config: DuckConfig,
    triggers: Vec<String>,
    phase: DuckPhase,
    phase_since_ms: u64,
    last_seen_ms: u64,
    last_clock_ms: Option<u64>,
    matched_process: Option<String>,
}

impl AutoDuckController {
    pub fn new(config: DuckConfig) -> Self {
        let triggers = config.normalized_triggers();
        Self {
            config,
            triggers,
            phase: DuckPhase::Idle,
            phase_since_ms: 0,
            last_seen_ms: 0,
            last_clock_ms: None,
            matched_process: None,
        }
    }

    pub fn config(&self) -> &DuckConfig {
        &self.config
    }

    pub fn set_config(&mut self, config: DuckConfig) {
        self.triggers = config.normalized_triggers();
        self.config = config;
        self.reset();
    }

    pub fn phase(&self) -> DuckPhase {
        self.phase
    }

    pub fn status(&self) -> DuckStatus {
        DuckStatus {
            phase: self.phase,
            action: self.current_action(),
            matched_process: self.matched_process.clone(),
        }
    }

    pub fn current_action(&self) -> Option<DuckAction> {
        if !self.config.enabled {
            return None;
        }
        match self.phase {
            DuckPhase::Engaged | DuckPhase::Releasing => Some(self.config.action),
            DuckPhase::Idle | DuckPhase::Holding => None,
        }
    }

    /// Output volume for `base_volume` (`0..=100`) under the current phase.
    pub fn apply_volume(&self, base_volume: u8) -> u8 {
        match self.current_action() {
            Some(DuckAction::Duck { level_percent }) => ducked_volume(base_volume, level_percent),
            _ => base_volume.min(100),
        }
    }

    pub fn is_playback_paused(&self) -> bool {
        matches!(self.current_action(), Some(DuckAction::Pause))
    }

    /// Advance with the current process image names observed at `now_ms`.
    pub fn update(&mut self, now_ms: u64, active_processes: &[String]) -> DuckStatus {
        if let Some(last) = self.last_clock_ms {
            if now_ms < last {
                match self.phase {
                    DuckPhase::Holding => self.phase_since_ms = now_ms,
                    DuckPhase::Engaged | DuckPhase::Releasing => self.last_seen_ms = now_ms,
                    DuckPhase::Idle => {}
                }
            }
        }
        self.last_clock_ms = Some(now_ms);

        if !self.config.enabled || self.triggers.is_empty() {
            self.reset();
            return self.status();
        }

        let active: Vec<String> = active_processes
            .iter()
            .map(|name| normalize_app_name(name))
            .filter(|name| !name.is_empty() && !is_ignored_app(name))
            .collect();
        let matched = self
            .triggers
            .iter()
            .find_map(|trigger| active.iter().find(|name| *name == trigger).cloned());

        match self.phase {
            DuckPhase::Idle => {
                if let Some(process) = matched {
                    self.matched_process = Some(process);
                    self.phase_since_ms = now_ms;
                    self.last_seen_ms = now_ms;
                    self.phase = if self.config.hold_ms == 0 {
                        DuckPhase::Engaged
                    } else {
                        DuckPhase::Holding
                    };
                }
            }
            DuckPhase::Holding => {
                if let Some(process) = matched {
                    self.matched_process = Some(process);
                    if now_ms.saturating_sub(self.phase_since_ms) >= self.config.hold_ms {
                        self.phase = DuckPhase::Engaged;
                        self.phase_since_ms = now_ms;
                        self.last_seen_ms = now_ms;
                    }
                } else {
                    self.reset();
                }
            }
            DuckPhase::Engaged => {
                if let Some(process) = matched {
                    self.matched_process = Some(process);
                    self.last_seen_ms = now_ms;
                } else if now_ms.saturating_sub(self.last_seen_ms) >= self.config.release_ms {
                    self.reset();
                } else {
                    self.phase = DuckPhase::Releasing;
                    self.phase_since_ms = now_ms;
                }
            }
            DuckPhase::Releasing => {
                if let Some(process) = matched {
                    self.phase = DuckPhase::Engaged;
                    self.matched_process = Some(process);
                    self.last_seen_ms = now_ms;
                } else if now_ms.saturating_sub(self.last_seen_ms) >= self.config.release_ms {
                    self.reset();
                }
            }
        }
        self.status()
    }

    fn reset(&mut self) {
        self.phase = DuckPhase::Idle;
        self.matched_process = None;
        self.phase_since_ms = 0;
        self.last_seen_ms = 0;
    }
}

impl Default for AutoDuckController {
    fn default() -> Self {
        Self::new(DuckConfig::default())
    }
}

#[cfg(test)]
#[path = "auto_duck_tests.rs"]
mod tests;
