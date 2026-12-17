//! Krakel filesystem layout rooted at `%LOCALAPPDATA%\Krakel`.

use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KrakelPaths {
    root: PathBuf,
}

impl KrakelPaths {
    pub fn from_root(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn bin_dir(&self) -> PathBuf {
        self.root.join("bin")
    }

    pub fn soloist_exe(&self) -> PathBuf {
        self.bin_dir().join("soloist.exe")
    }

    pub fn soloist_data_dir(&self) -> PathBuf {
        self.root.join("soloist").join("data")
    }

    pub fn soloist_cache_dir(&self) -> PathBuf {
        self.root.join("soloist").join("cache")
    }

    pub fn config_file(&self) -> PathBuf {
        self.root.join("config.json")
    }

    pub fn state_file(&self) -> PathBuf {
        self.root.join("state.json")
    }

    pub fn logs_dir(&self) -> PathBuf {
        self.root.join("logs")
    }
}

/// Platform base directory for local app data without pulling in extra crates.
pub fn local_app_data() -> PathBuf {
    if let Some(value) = std::env::var_os("LOCALAPPDATA") {
        if !value.is_empty() {
            return PathBuf::from(value);
        }
    }
    if let Some(value) = std::env::var_os("XDG_DATA_HOME") {
        if !value.is_empty() {
            return PathBuf::from(value);
        }
    }
    if let Some(home) = std::env::var_os("HOME") {
        if !home.is_empty() {
            return PathBuf::from(home).join(".local").join("share");
        }
    }
    PathBuf::from(".")
}

pub fn default_paths() -> KrakelPaths {
    KrakelPaths::from_root(local_app_data().join("Krakel"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_is_under_local_app_data_krakel() {
        let paths = KrakelPaths::from_root("C:/Users/me/AppData/Local/Krakel");
        assert_eq!(
            paths.soloist_exe(),
            PathBuf::from("C:/Users/me/AppData/Local/Krakel/bin/soloist.exe")
        );
        assert_eq!(
            paths.soloist_data_dir(),
            PathBuf::from("C:/Users/me/AppData/Local/Krakel/soloist/data")
        );
        assert_eq!(
            paths.soloist_cache_dir(),
            PathBuf::from("C:/Users/me/AppData/Local/Krakel/soloist/cache")
        );
        assert!(paths.config_file().ends_with("Krakel/config.json"));
    }
}
