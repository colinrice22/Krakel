use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use krakel_soloist::updater::UpdateFuture;
use krakel_soloist::{
    expiry_warning_days, is_expiry_warning, sha256_hex, Backoff, ExitAction, SoloistLaunch,
    Supervisor, UpdateError, UpdateHook, UpdateReason, VerifiedRelease, FAULT_BANNER,
};

const FAKE_ZIP: &[u8] = b"PK\x03\x04soloist.exe";

#[derive(Clone, Default)]
struct MockHook {
    downloads: Arc<AtomicUsize>,
    swaps: Arc<AtomicUsize>,
    install_dir: Arc<std::sync::Mutex<Option<String>>>,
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
        Ok(VerifiedRelease {
            url: url.to_string(),
            sha256: sha256_hex(archive),
            archive: archive.to_vec(),
        })
    }

    fn swap(&self, _release: &VerifiedRelease, install_dir: &Path) -> Result<(), UpdateError> {
        self.swaps.fetch_add(1, Ordering::SeqCst);
        *self.install_dir.lock().unwrap() = Some(install_dir.display().to_string());
        Ok(())
    }
}

#[test]
fn backoff_schedule_caps_at_five_rapid_retries() {
    let mut backoff = Backoff::new();
    let expected = [1, 2, 5, 15, 15];
    for (index, seconds) in expected.iter().enumerate() {
        let action = backoff.plan(Some(1), None, Duration::from_secs(1));
        assert_eq!(
            action,
            ExitAction::Reconnect {
                delay: Duration::from_secs(*seconds),
                retry: index + 1,
            }
        );
    }
    let fault = backoff.plan(Some(1), None, Duration::from_secs(1));
    match fault {
        ExitAction::Fault { message } => assert!(message.contains(FAULT_BANNER)),
        other => panic!("unexpected action: {other:?}"),
    }
}

#[test]
fn stable_uptime_resets_rapid_retry_counter() {
    let mut backoff = Backoff::new();
    for _ in 0..5 {
        backoff.plan(Some(1), None, Duration::from_secs(1));
    }
    assert_eq!(backoff.rapid_retries(), 5);
    let action = backoff.plan(Some(1), None, Duration::from_secs(120));
    assert_eq!(
        action,
        ExitAction::Reconnect {
            delay: Duration::from_secs(1),
            retry: 1,
        }
    );
}

#[test]
fn exit_code_10_and_expiry_warnings_request_update() {
    let mut backoff = Backoff::new();
    assert_eq!(
        backoff.plan(Some(10), None, Duration::from_secs(1)),
        ExitAction::Update(UpdateReason::ExitCode10)
    );
    assert_eq!(
        backoff.plan(Some(1), Some(6), Duration::from_secs(1)),
        ExitAction::Update(UpdateReason::ExpiryWarning { days: 6 })
    );
    assert_eq!(
        backoff.plan(Some(1), Some(7), Duration::from_secs(1)),
        ExitAction::Reconnect {
            delay: Duration::from_secs(1),
            retry: 1,
        }
    );
}

#[test]
fn parses_stderr_expiry_warnings_under_seven_days() {
    assert_eq!(expiry_warning_days("build expires in 6 days"), Some(6));
    assert_eq!(expiry_warning_days("expires in 2d"), Some(2));
    assert_eq!(expiry_warning_days("build expired"), Some(0));
    assert_eq!(expiry_warning_days("build expires in 7 days"), None);
    assert_eq!(expiry_warning_days("song expired in cache"), None);
    assert!(is_expiry_warning(
        "WARNING: Soloist build expires in 5 days"
    ));
}

#[tokio::test]
async fn exit_code_10_invokes_update_hook() {
    let hook = MockHook::default();
    let dir = tempfile::tempdir().unwrap();
    let launch = SoloistLaunch::new(
        dir.path().join("soloist.exe"),
        dir.path().join("data"),
        dir.path().join("cache"),
    );
    let mut supervisor = Supervisor::new(launch, hook.clone());
    let (action, release) = supervisor
        .handle_exit(Some(10), Duration::from_secs(5), None)
        .await
        .unwrap();
    assert_eq!(action, ExitAction::Update(UpdateReason::ExitCode10));
    assert!(release.is_some());
    assert_eq!(hook.downloads.load(Ordering::SeqCst), 1);
    assert_eq!(hook.swaps.load(Ordering::SeqCst), 1);
    assert_eq!(
        hook.install_dir.lock().unwrap().as_deref(),
        Some(dir.path().to_string_lossy().as_ref())
    );
    assert_eq!(supervisor.backoff.rapid_retries(), 0);
}

#[tokio::test]
async fn stderr_warning_invokes_update_hook() {
    let hook = MockHook::default();
    let dir = tempfile::tempdir().unwrap();
    let launch = SoloistLaunch::new(
        dir.path().join("soloist.exe"),
        dir.path().join("data"),
        dir.path().join("cache"),
    );
    let mut supervisor = Supervisor::new(launch, hook.clone());
    let update = supervisor
        .handle_stderr_line("WARNING: Soloist build expires in 4 days")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(update.0, UpdateReason::ExpiryWarning { days: 4 });
    assert_eq!(hook.swaps.load(Ordering::SeqCst), 1);
    assert!(supervisor
        .handle_stderr_line("normal playback log line")
        .await
        .unwrap()
        .is_none());
}
