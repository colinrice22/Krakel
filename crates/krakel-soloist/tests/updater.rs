use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use krakel_soloist::updater::UpdateFuture;
use krakel_soloist::{
    atomic_swap_executable, sha256_hex, update_soloist, UpdateError, UpdateHook, VerifiedRelease,
    OFFICIAL_RELEASE_URL,
};

const FAKE_ZIP: &[u8] = b"PK\x03\x04fake-central-directory-soloist.exe-payload";

#[derive(Clone, Default)]
struct MockHook {
    downloads: Arc<AtomicUsize>,
    verifies: Arc<AtomicUsize>,
    swaps: Arc<AtomicUsize>,
}

impl UpdateHook for MockHook {
    fn download<'a>(&'a self, _url: &'a str) -> UpdateFuture<'a, Result<Vec<u8>, UpdateError>> {
        let downloads = self.downloads.clone();
        Box::pin(async move {
            downloads.fetch_add(1, Ordering::SeqCst);
            Ok(FAKE_ZIP.to_vec())
        })
    }

    fn verify(&self, archive: &[u8], url: &str) -> Result<VerifiedRelease, UpdateError> {
        self.verifies.fetch_add(1, Ordering::SeqCst);
        Ok(VerifiedRelease {
            url: url.to_string(),
            sha256: sha256_hex(archive),
            archive: archive.to_vec(),
        })
    }

    fn swap(&self, _release: &VerifiedRelease, _install_dir: &Path) -> Result<(), UpdateError> {
        self.swaps.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
}

#[tokio::test]
async fn update_flow_downloads_verifies_and_swaps() {
    let hook = MockHook::default();
    let dir = tempfile::tempdir().unwrap();
    let release = update_soloist(&hook, OFFICIAL_RELEASE_URL, dir.path())
        .await
        .unwrap();
    assert_eq!(release.url, OFFICIAL_RELEASE_URL);
    assert_eq!(release.sha256, sha256_hex(FAKE_ZIP));
    assert_eq!(hook.downloads.load(Ordering::SeqCst), 1);
    assert_eq!(hook.verifies.load(Ordering::SeqCst), 1);
    assert_eq!(hook.swaps.load(Ordering::SeqCst), 1);
}

#[test]
fn verifies_official_zip_magic_and_payload() {
    let release = krakel_soloist::updater::verify_release_archive(FAKE_ZIP, "url").unwrap();
    assert_eq!(release.archive, FAKE_ZIP);
    assert_eq!(release.sha256.len(), 64);

    assert!(krakel_soloist::updater::verify_release_archive(b"not a zip", "url").is_err());
    assert!(krakel_soloist::updater::verify_release_archive(b"PK\x03\x04no-exe", "url").is_err());
}

#[test]
fn atomic_swap_replaces_target_and_cleans_backup() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("soloist.exe");
    let staged = dir.path().join("soloist.exe.new");
    std::fs::write(&target, b"old").unwrap();
    std::fs::write(&staged, b"new").unwrap();
    atomic_swap_executable(&staged, &target).unwrap();
    assert_eq!(std::fs::read(&target).unwrap(), b"new");
    assert!(!staged.exists());
    assert!(!dir.path().join("soloist.exe.bak").exists());
}
