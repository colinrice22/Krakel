use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::process::Command;

use sha2::{Digest, Sha256};

pub const OFFICIAL_RELEASE_URL: &str =
    "https://soloist-builds.spotifycdn.com/soloist_release_windows_x86_64.zip";
pub const SOLOIST_EXE_NAME: &str = "soloist.exe";

#[derive(Debug, thiserror::Error)]
pub enum UpdateError {
    #[error("release download failed: {0}")]
    Download(String),
    #[error("invalid release archive: {0}")]
    InvalidArchive(String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("update hook failed: {0}")]
    Hook(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateReason {
    ExpiryWarning { days: u32 },
    ExitCode10,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedRelease {
    pub url: String,
    pub sha256: String,
    pub archive: Vec<u8>,
}

pub type UpdateFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Download, verification, and swap seam so offline tests can mock updates.
pub trait UpdateHook: Send + Sync {
    fn download<'a>(&'a self, url: &'a str) -> UpdateFuture<'a, Result<Vec<u8>, UpdateError>>;
    fn verify(&self, archive: &[u8], url: &str) -> Result<VerifiedRelease, UpdateError>;
    fn swap(&self, release: &VerifiedRelease, install_dir: &Path) -> Result<(), UpdateError>;
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn contains_subslice(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty()
        && haystack
            .windows(needle.len())
            .any(|window| window == needle)
}

pub fn verify_release_archive(archive: &[u8], url: &str) -> Result<VerifiedRelease, UpdateError> {
    if archive.len() < 4 || &archive[..4] != b"PK\x03\x04" {
        return Err(UpdateError::InvalidArchive(
            "not a ZIP local file archive".into(),
        ));
    }
    if !contains_subslice(archive, SOLOIST_EXE_NAME.as_bytes()) {
        return Err(UpdateError::InvalidArchive(format!(
            "archive does not contain {SOLOIST_EXE_NAME}"
        )));
    }
    Ok(VerifiedRelease {
        url: url.to_string(),
        sha256: sha256_hex(archive),
        archive: archive.to_vec(),
    })
}

/// Move a staged executable over the installed one with a rollback copy.
pub fn atomic_swap_executable(staged: &Path, target: &Path) -> Result<(), UpdateError> {
    if !staged.is_file() {
        return Err(UpdateError::InvalidArchive(format!(
            "staged executable missing: {}",
            staged.display()
        )));
    }
    let parent = target.parent().ok_or_else(|| {
        UpdateError::InvalidArchive(format!("target has no parent: {}", target.display()))
    })?;
    std::fs::create_dir_all(parent)?;
    let backup = target.with_extension("exe.bak");
    if target.exists() {
        if backup.exists() {
            let _ = std::fs::remove_file(&backup);
        }
        std::fs::rename(target, &backup)?;
        if let Err(err) = std::fs::rename(staged, target) {
            let _ = std::fs::rename(&backup, target);
            return Err(err.into());
        }
        let _ = std::fs::remove_file(&backup);
    } else {
        std::fs::rename(staged, target)?;
    }
    Ok(())
}

fn find_file(dir: &Path, name: &str) -> Option<PathBuf> {
    for entry in std::fs::read_dir(dir).ok()?.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if let Some(found) = find_file(&path, name) {
                return Some(found);
            }
        } else if path.file_name().and_then(|n| n.to_str()) == Some(name) {
            return Some(path);
        }
    }
    None
}

#[cfg(windows)]
fn extract_zip(zip: &Path, out_dir: &Path) -> Result<(), UpdateError> {
    let status = Command::new("tar")
        .arg("-xf")
        .arg(zip)
        .arg("-C")
        .arg(out_dir)
        .arg(SOLOIST_EXE_NAME)
        .status()
        .map_err(|err| UpdateError::InvalidArchive(format!("failed to run tar: {err}")))?;
    if !status.success() {
        return Err(UpdateError::InvalidArchive(format!(
            "tar exited with {status}"
        )));
    }
    Ok(())
}

#[cfg(not(windows))]
fn extract_zip(zip: &Path, out_dir: &Path) -> Result<(), UpdateError> {
    let status = Command::new("unzip")
        .arg("-o")
        .arg(zip)
        .arg(SOLOIST_EXE_NAME)
        .arg("-d")
        .arg(out_dir)
        .status()
        .map_err(|err| UpdateError::InvalidArchive(format!("failed to run unzip: {err}")))?;
    if !status.success() {
        return Err(UpdateError::InvalidArchive(format!(
            "unzip exited with {status}"
        )));
    }
    Ok(())
}

fn stage_executable(archive: &[u8], install_dir: &Path) -> Result<(PathBuf, PathBuf), UpdateError> {
    std::fs::create_dir_all(install_dir)?;
    let staging = install_dir.join(format!(".krakel-soloist-update-{}", std::process::id()));
    if staging.exists() {
        std::fs::remove_dir_all(&staging)?;
    }
    std::fs::create_dir_all(&staging)?;
    let zip_path = staging.join("soloist.zip");
    std::fs::write(&zip_path, archive)?;
    extract_zip(&zip_path, &staging)?;
    let staged = find_file(&staging, SOLOIST_EXE_NAME).ok_or_else(|| {
        UpdateError::InvalidArchive(format!("{SOLOIST_EXE_NAME} missing after extraction"))
    })?;
    Ok((staging, staged))
}

#[derive(Debug, Default, Clone, Copy)]
pub struct OfficialUpdateHook;

impl UpdateHook for OfficialUpdateHook {
    fn download<'a>(&'a self, url: &'a str) -> UpdateFuture<'a, Result<Vec<u8>, UpdateError>> {
        Box::pin(async move {
            let client = reqwest::Client::builder()
                .build()
                .map_err(|err| UpdateError::Download(err.to_string()))?;
            let response = client
                .get(url)
                .send()
                .await
                .map_err(|err| UpdateError::Download(err.to_string()))?;
            if !response.status().is_success() {
                return Err(UpdateError::Download(format!("HTTP {}", response.status())));
            }
            let bytes = response
                .bytes()
                .await
                .map_err(|err| UpdateError::Download(err.to_string()))?;
            Ok(bytes.to_vec())
        })
    }

    fn verify(&self, archive: &[u8], url: &str) -> Result<VerifiedRelease, UpdateError> {
        verify_release_archive(archive, url)
    }

    fn swap(&self, release: &VerifiedRelease, install_dir: &Path) -> Result<(), UpdateError> {
        let (staging, staged) = stage_executable(&release.archive, install_dir)?;
        let target = install_dir.join(SOLOIST_EXE_NAME);
        let result = atomic_swap_executable(&staged, &target);
        let _ = std::fs::remove_dir_all(&staging);
        result
    }
}

pub async fn update_soloist(
    hook: &dyn UpdateHook,
    url: &str,
    install_dir: &Path,
) -> Result<VerifiedRelease, UpdateError> {
    let archive = hook.download(url).await?;
    let release = hook.verify(&archive, url)?;
    hook.swap(&release, install_dir)?;
    Ok(release)
}
