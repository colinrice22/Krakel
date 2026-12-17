use std::path::{Path, PathBuf};
use std::time::Duration;

use notify::event::{ModifyKind, RenameMode};
use notify::{recommended_watcher, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use tokio::sync::mpsc;

use crate::error::Result;
use crate::scanner::{extract_track, is_audio_path, relative_to};
use crate::LibraryStore;

/// Live filesystem watcher that applies incremental add/modify/remove events to SQLite.
pub struct LibraryWatcher {
    root: PathBuf,
    _watcher: RecommendedWatcher,
}

impl LibraryWatcher {
    /// Start watching `root` recursively; events are processed on a Tokio task.
    pub fn start(root: impl AsRef<Path>, store: LibraryStore) -> Result<Self> {
        let root = root.as_ref().to_path_buf();
        let (tx, mut rx) = mpsc::unbounded_channel::<notify::Result<Event>>();
        let mut watcher = recommended_watcher(move |event| {
            let _ = tx.send(event);
        })?;
        watcher.watch(&root, RecursiveMode::Recursive)?;

        let task_root = root.clone();
        tokio::spawn(async move {
            while let Some(event) = rx.recv().await {
                if let Ok(event) = event {
                    let _ = apply_fs_event(&store, &task_root, event).await;
                }
            }
        });
        Ok(Self {
            root,
            _watcher: watcher,
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }
}

/// Apply a single notify event to the SQLite index.
pub async fn apply_fs_event(store: &LibraryStore, root: &Path, event: Event) -> Result<()> {
    if matches!(event.kind, EventKind::Access(_)) {
        return Ok(());
    }
    let is_remove = matches!(event.kind, EventKind::Remove(_))
        || matches!(
            event.kind,
            EventKind::Modify(ModifyKind::Name(RenameMode::From))
        );
    if is_remove {
        for path in &event.paths {
            remove_under(store, root, path).await?;
        }
        return Ok(());
    }

    for path in &event.paths {
        let rel_path = relative_to(root, path);
        if rel_path.is_empty() {
            continue;
        }
        if !is_audio_path(path) && path.exists() {
            continue;
        }
        if path.is_file() {
            match extract_track(root, path) {
                Ok(Some(track)) => store.upsert_local_track(&track).await?,
                Ok(None) => {}
                Err(_) => {
                    // File may still be mid-write; retry once after a short delay.
                    tokio::time::sleep(Duration::from_millis(100)).await;
                    if let Ok(Some(track)) = extract_track(root, path) {
                        store.upsert_local_track(&track).await?;
                    }
                }
            }
        } else if !path.exists() {
            remove_under(store, root, path).await?;
        }
    }
    Ok(())
}

async fn remove_under(store: &LibraryStore, root: &Path, path: &Path) -> Result<()> {
    let rel = relative_to(root, path);
    if rel.is_empty() {
        return Ok(());
    }
    let prefix = format!("{rel}/");
    for track in store.list_local_tracks().await? {
        if track.rel_path == rel || track.rel_path.starts_with(&prefix) {
            store
                .remove_local_track_by_rel_path(&track.rel_path)
                .await?;
        }
    }
    Ok(())
}
