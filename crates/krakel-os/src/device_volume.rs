//! Per-output-device volume memory keyed by Windows render endpoint ID.
//!
//! The state machine saves the active volume under the outgoing endpoint when
//! the default endpoint changes and restores the remembered (or fallback)
//! volume for the incoming endpoint. Volumes are always clamped to `0..=100`.

use std::collections::BTreeMap;
use std::path::Path;

pub const MIN_VOLUME: u8 = 0;
pub const MAX_VOLUME: u8 = 100;
pub const DEFAULT_REMEMBERED_VOLUME: u8 = 40;
pub const VOLUME_MEMORY_HEADER: &str = "krakel-device-volume-v1";

pub fn clamp_volume(volume: u8) -> u8 {
    volume.clamp(MIN_VOLUME, MAX_VOLUME)
}

pub fn normalize_endpoint_id(endpoint: Option<&str>) -> Option<String> {
    endpoint
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EndpointChange {
    pub previous: Option<String>,
    pub current: Option<String>,
    pub saved_volume: Option<u8>,
    pub restored_volume: Option<u8>,
}

impl EndpointChange {
    pub fn is_noop(&self) -> bool {
        self.previous == self.current
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceVolumeMemory {
    enabled: bool,
    active_endpoint: Option<String>,
    current_volume: u8,
    fallback_volume: u8,
    volumes: BTreeMap<String, u8>,
}

impl DeviceVolumeMemory {
    pub fn new(enabled: bool, fallback_volume: u8) -> Self {
        let fallback = clamp_volume(fallback_volume);
        Self {
            enabled,
            active_endpoint: None,
            current_volume: fallback,
            fallback_volume: fallback,
            volumes: BTreeMap::new(),
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    pub fn active_endpoint(&self) -> Option<&str> {
        self.active_endpoint.as_deref()
    }

    pub fn current_volume(&self) -> u8 {
        self.current_volume
    }

    pub fn fallback_volume(&self) -> u8 {
        self.fallback_volume
    }

    pub fn remembered_count(&self) -> usize {
        self.volumes.len()
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        if enabled && !self.enabled {
            if let Some(endpoint) = self.active_endpoint.clone() {
                self.volumes.insert(endpoint, self.current_volume);
            }
        }
        self.enabled = enabled;
    }

    /// React to a default render endpoint change observed by the platform.
    pub fn on_default_endpoint_changed(&mut self, observed: Option<&str>) -> EndpointChange {
        let next = match observed {
            Some(raw) => {
                let trimmed = raw.trim();
                if trimmed.is_empty() {
                    return self.no_change();
                }
                Some(trimmed.to_string())
            }
            None => None,
        };
        if next == self.active_endpoint {
            return self.no_change();
        }

        let previous = self.active_endpoint.clone();
        let mut saved_volume = None;
        if self.enabled {
            if let Some(prev) = previous.as_deref() {
                self.volumes.insert(prev.to_string(), self.current_volume);
                saved_volume = Some(self.current_volume);
            }
        }

        self.active_endpoint = next.clone();
        let mut restored_volume = None;
        if self.enabled {
            if let Some(id) = next.as_deref() {
                let volume = self
                    .volumes
                    .get(id)
                    .copied()
                    .unwrap_or(self.fallback_volume);
                self.current_volume = volume;
                restored_volume = Some(volume);
            }
        }

        EndpointChange {
            previous,
            current: next,
            saved_volume,
            restored_volume,
        }
    }

    fn no_change(&self) -> EndpointChange {
        EndpointChange {
            previous: self.active_endpoint.clone(),
            current: self.active_endpoint.clone(),
            saved_volume: None,
            restored_volume: None,
        }
    }

    pub fn on_volume_changed(&mut self, volume: u8) -> u8 {
        let clamped = clamp_volume(volume);
        self.current_volume = clamped;
        if self.enabled {
            if let Some(endpoint) = self.active_endpoint.clone() {
                self.volumes.insert(endpoint, clamped);
            }
        }
        clamped
    }

    /// Store a remembered volume for an endpoint, clamped to `0..=100`.
    pub fn remember(&mut self, endpoint: &str, volume: u8) -> Option<u8> {
        let id = normalize_endpoint_id(Some(endpoint))?;
        let clamped = clamp_volume(volume);
        self.volumes.insert(id.clone(), clamped);
        if self.active_endpoint.as_deref() == Some(id.as_str()) {
            self.current_volume = clamped;
        }
        Some(clamped)
    }

    pub fn remembered_volume(&self, endpoint: &str) -> Option<u8> {
        let id = normalize_endpoint_id(Some(endpoint))?;
        self.volumes.get(&id).copied()
    }

    pub fn encode(&self) -> String {
        let mut out = String::from(VOLUME_MEMORY_HEADER);
        out.push('\n');
        for (endpoint, volume) in &self.volumes {
            out.push_str(endpoint);
            out.push('\t');
            out.push_str(&volume.to_string());
            out.push('\n');
        }
        out
    }

    pub fn decode(text: &str, enabled: bool, fallback_volume: u8) -> Self {
        let mut memory = Self::new(enabled, fallback_volume);
        let mut lines = text.lines();
        if lines.next().map(str::trim) != Some(VOLUME_MEMORY_HEADER) {
            return memory;
        }
        for line in lines {
            let Some((endpoint, value)) = line.split_once('\t') else {
                continue;
            };
            let Some(id) = normalize_endpoint_id(Some(endpoint)) else {
                continue;
            };
            let Ok(volume) = value.trim().parse::<u8>() else {
                continue;
            };
            memory.volumes.insert(id, clamp_volume(volume));
        }
        memory
    }

    pub fn load_file(path: &Path, enabled: bool, fallback_volume: u8) -> Self {
        match std::fs::read_to_string(path) {
            Ok(text) => Self::decode(&text, enabled, fallback_volume),
            Err(_) => Self::new(enabled, fallback_volume),
        }
    }

    pub fn save_file(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        std::fs::write(path, self.encode())
    }
}

impl Default for DeviceVolumeMemory {
    fn default() -> Self {
        Self::new(false, DEFAULT_REMEMBERED_VOLUME)
    }
}

#[cfg(test)]
#[path = "device_volume_tests.rs"]
mod tests;
