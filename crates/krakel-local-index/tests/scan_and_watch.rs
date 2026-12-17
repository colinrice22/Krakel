mod common;

use common::{local_track, wait_for_tracks, write_tagged_wav, TagSpec};
use krakel_local_index::{
    extract_track, is_audio_path, scan_directory, LibraryStore, LibraryWatcher,
};

#[tokio::test]
async fn scan_extracts_metadata_hash_and_artwork() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let song = root.join("Artist").join("Album").join("01 Song.wav");
    write_tagged_wav(
        &song,
        &TagSpec::new("Song Title", "Artist; Guest")
            .album("Album Name")
            .album_artist("Album Artist")
            .track(3)
            .disc(1)
            .year(2024)
            .artwork()
            .seed(1),
    );
    write_tagged_wav(
        &root.join("loose.wav"),
        &TagSpec::new("Loose", "Nobody").seed(2),
    );
    std::fs::write(root.join("notes.txt"), b"ignore me").unwrap();

    let store = LibraryStore::open_in_memory().await.unwrap();
    let report = scan_directory(&store, root).await.unwrap();
    assert_eq!(report.added, 2);
    assert_eq!(report.updated, 0);
    assert_eq!(report.removed, 0);
    assert_eq!(report.total, 2);

    let tracks = store.list_local_tracks().await.unwrap();
    let track = tracks
        .iter()
        .find(|track| track.rel_path == "Artist/Album/01 Song.wav")
        .unwrap();
    assert!(track.id.starts_with("lt_"));
    assert_eq!(track.title, "Song Title");
    assert_eq!(
        track.artists,
        vec!["Artist".to_string(), "Guest".to_string()]
    );
    assert_eq!(track.album.as_deref(), Some("Album Name"));
    assert_eq!(track.album_artist.as_deref(), Some("Album Artist"));
    assert_eq!(track.track_no, Some(3));
    assert_eq!(track.disc_no, Some(1));
    assert_eq!(track.year, Some(2024));
    assert!(track.has_artwork);
    assert!(track.duration_ms >= 900 && track.duration_ms <= 1_100);
    assert_eq!(track.content_sha256.len(), 64);
    assert!(track.mtime > 0);
    assert!(track.remote_track_id.is_none());
    assert!(track.remote_audio_url.is_none());

    let loose = tracks
        .iter()
        .find(|track| track.rel_path == "loose.wav")
        .unwrap();
    assert!(!loose.has_artwork);
    assert_eq!(loose.title, "Loose");
    assert!(is_audio_path(&root.join("x.FLAC")));
    assert!(!is_audio_path(&root.join("notes.txt")));
    assert!(extract_track(root, &root.join("notes.txt"))
        .unwrap()
        .is_none());
}

#[tokio::test]
async fn rescan_tracks_adds_updates_removes_and_preserves_remote_source() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let first = root.join("a.wav");
    let second = root.join("b.wav");
    write_tagged_wav(&first, &TagSpec::new("Alpha", "Artist").seed(1));
    write_tagged_wav(&second, &TagSpec::new("Beta", "Artist").seed(2));

    let store = LibraryStore::open_in_memory().await.unwrap();
    let first_scan = scan_directory(&store, root).await.unwrap();
    assert_eq!(first_scan.added, 2);

    let unchanged = scan_directory(&store, root).await.unwrap();
    assert_eq!(unchanged.added, 0);
    assert_eq!(unchanged.updated, 0);
    assert_eq!(unchanged.removed, 0);

    let alpha = store
        .local_track_by_rel_path("a.wav")
        .await
        .unwrap()
        .unwrap();
    assert!(store
        .set_remote_source(
            &alpha.id,
            Some("spotify:track:abc"),
            Some("http://127.0.0.1:8788/sync/file/abc/a.wav"),
        )
        .await
        .unwrap());

    write_tagged_wav(&first, &TagSpec::new("Alpha Remaster", "Artist").seed(3));
    std::fs::remove_file(&second).unwrap();
    write_tagged_wav(
        &root.join("c.wav"),
        &TagSpec::new("Gamma", "Artist").seed(4),
    );

    let delta = scan_directory(&store, root).await.unwrap();
    assert_eq!(delta.added, 1);
    assert_eq!(delta.updated, 1);
    assert_eq!(delta.removed, 1);
    assert_eq!(delta.total, 2);

    let updated = store
        .local_track_by_rel_path("a.wav")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(updated.title, "Alpha Remaster");
    assert_eq!(
        updated.remote_track_id.as_deref(),
        Some("spotify:track:abc")
    );
    assert!(updated.remote_audio_url.is_some());
    let by_remote = store
        .local_track_by_remote_id("spotify:track:abc")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(by_remote.id, updated.id);
    assert!(store
        .local_track_by_rel_path("b.wav")
        .await
        .unwrap()
        .is_none());

    let placeholder = local_track("lt_remote", "d.wav", "Remote", "Artist");
    store.upsert_local_track(&placeholder).await.unwrap();
    assert_eq!(store.count_local_tracks().await.unwrap(), 3);
}

#[tokio::test]
async fn watcher_applies_add_modify_and_remove_events() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let store = LibraryStore::open_in_memory().await.unwrap();
    let watcher = LibraryWatcher::start(root, store.clone()).unwrap();
    assert_eq!(watcher.root(), root);

    let file = root.join("nested").join("watched.wav");
    write_tagged_wav(&file, &TagSpec::new("First", "Watcher").seed(1));
    assert!(
        wait_for_tracks(&store, |tracks| {
            tracks.len() == 1 && tracks[0].title == "First"
        })
        .await,
        "watcher did not index created file"
    );
    let track = store.list_local_tracks().await.unwrap().remove(0);
    assert_eq!(track.rel_path, "nested/watched.wav");

    write_tagged_wav(&file, &TagSpec::new("Second", "Watcher").seed(2));
    assert!(
        wait_for_tracks(&store, |tracks| {
            tracks.len() == 1 && tracks[0].title == "Second"
        })
        .await,
        "watcher did not update modified file"
    );

    std::fs::remove_file(&file).unwrap();
    assert!(
        wait_for_tracks(&store, |tracks| tracks.is_empty()).await,
        "watcher did not remove deleted file"
    );
    drop(watcher);
}
