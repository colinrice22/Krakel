mod common;

use common::local_track;
use krakel_local_index::{LibraryStore, LocalTrack};
use krakel_model::{AudioSource, IosSyncStatus, PlayEvent};

fn play_event(
    track_ref: &str,
    source: AudioSource,
    title: &str,
    artist: &str,
    played_ms: u64,
    played_at: &str,
) -> PlayEvent {
    PlayEvent {
        track_ref: track_ref.into(),
        source,
        title: title.into(),
        artist: artist.into(),
        album: "Album".into(),
        duration_ms: 200_000,
        played_ms,
        played_at: played_at.into(),
    }
}

#[tokio::test]
async fn history_logs_only_qualified_plays_and_aggregates_stats() {
    let store = LibraryStore::open_in_memory().await.unwrap();
    let short = play_event(
        "spotify:track:short",
        AudioSource::Spotify,
        "Short",
        "Nobody",
        29_999,
        "2026-12-17T00:00:00Z",
    );
    assert!(!store.log_play(&short).await.unwrap());
    assert_eq!(store.total_plays().await.unwrap(), 0);

    let plays = [
        play_event(
            "spotify:track:a",
            AudioSource::Spotify,
            "Song A",
            "Artist A",
            60_000,
            "2026-12-17T00:00:01Z",
        ),
        play_event(
            "local:lt_1",
            AudioSource::Local,
            "Song B",
            "Artist B",
            40_000,
            "2026-12-17T00:00:02Z",
        ),
        play_event(
            "spotify:track:a",
            AudioSource::Spotify,
            "Song A",
            "Artist A",
            45_000,
            "2026-12-17T00:00:03Z",
        ),
    ];
    for event in &plays {
        assert!(store.log_play(event).await.unwrap());
    }

    assert_eq!(store.total_plays().await.unwrap(), 3);
    assert_eq!(store.total_listening_ms().await.unwrap(), 145_000);

    let top_tracks = store.top_tracks(5).await.unwrap();
    assert_eq!(top_tracks.len(), 2);
    assert_eq!(top_tracks[0].track_ref, "spotify:track:a");
    assert_eq!(top_tracks[0].plays, 2);
    assert_eq!(top_tracks[0].played_ms, 105_000);
    assert_eq!(top_tracks[1].track_ref, "local:lt_1");

    let top_artists = store.top_artists(5).await.unwrap();
    assert_eq!(top_artists[0].artist, "Artist A");
    assert_eq!(top_artists[0].plays, 2);
    assert_eq!(top_artists[1].artist, "Artist B");

    let recent = store.recent_plays(2).await.unwrap();
    assert_eq!(recent.len(), 2);
    assert_eq!(recent[0].played_at, "2026-12-17T00:00:03Z");
    assert_eq!(recent[0].source, AudioSource::Spotify);
    assert_eq!(recent[1].played_at, "2026-12-17T00:00:02Z");
    assert_eq!(recent[1].source, AudioSource::Local);

    let stats = store.history_stats(1).await.unwrap();
    assert_eq!(stats.total_plays, 3);
    assert_eq!(stats.total_listening_ms, 145_000);
    assert_eq!(stats.top_tracks.len(), 1);
    assert_eq!(stats.top_artists.len(), 1);
}

#[tokio::test]
async fn ios_sync_diff_tracks_pending_synced_changes_and_stale_rows() {
    let store = LibraryStore::open_in_memory().await.unwrap();
    let mut first = local_track("lt_1", "Artist/Album/One.wav", "One", "Artist");
    first.content_sha256 = "hash-one".into();
    let mut second = local_track("lt_2", "Artist/Album/Two.wav", "Two", "Artist");
    second.content_sha256 = "hash-two".into();
    store.upsert_local_track(&first).await.unwrap();
    store.upsert_local_track(&second).await.unwrap();

    let udid = "00008110-001A";
    let initial = store.ios_sync_diff(udid).await.unwrap();
    assert_eq!(initial.pending.len(), 2);
    assert!(initial.synced.is_empty());
    assert!(initial.stale.is_empty());
    let first_pending = &initial.pending[0];
    assert_eq!(first_pending.local_rel_path, "Artist/Album/One.wav");
    assert_eq!(first_pending.flat_ios_filename, "Artist__Album__One.wav");
    assert_eq!(first_pending.content_sha256, "hash-one");
    assert_eq!(first_pending.status, IosSyncStatus::Pending);

    store
        .mark_ios_synced(
            udid,
            "Artist/Album/One.wav",
            "Artist__Album__One.wav",
            "hash-one",
        )
        .await
        .unwrap();
    let after_one = store.ios_sync_diff(udid).await.unwrap();
    assert_eq!(after_one.pending.len(), 1);
    assert_eq!(after_one.synced.len(), 1);
    assert_eq!(after_one.synced[0].local_rel_path, "Artist/Album/One.wav");
    assert!(after_one.synced[0].synced_at.is_some());
    assert_eq!(after_one.pending[0].local_rel_path, "Artist/Album/Two.wav");

    store
        .upsert_ios_sync_state(&krakel_local_index::IosSyncRecord {
            device_udid: udid.into(),
            local_rel_path: "Artist/Album/Two.wav".into(),
            flat_ios_filename: "Artist__Album__Two.wav".into(),
            content_sha256: "hash-two".into(),
            synced_at: None,
            status: IosSyncStatus::Failed("usb unplugged".into()),
        })
        .await
        .unwrap();
    let failed = store.ios_sync_diff(udid).await.unwrap();
    assert_eq!(
        failed.pending[0].status,
        IosSyncStatus::Failed("usb unplugged".into())
    );

    // Content change invalidates the synced record.
    first.content_sha256 = "hash-one-v2".into();
    store.upsert_local_track(&first).await.unwrap();
    let changed = store.ios_sync_diff(udid).await.unwrap();
    assert_eq!(changed.synced.len(), 0);
    assert_eq!(changed.pending.len(), 2);
    assert_eq!(changed.pending[0].content_sha256, "hash-one-v2");

    // Another device is isolated.
    let other_device = store.ios_sync_diff("other-udid").await.unwrap();
    assert_eq!(other_device.pending.len(), 2);
    assert!(other_device.synced.is_empty());
    assert!(other_device.stale.is_empty());

    // Removing a local file turns its device state into a stale prune candidate.
    store
        .remove_local_track_by_rel_path("Artist/Album/Two.wav")
        .await
        .unwrap();
    let pruned = store.ios_sync_diff(udid).await.unwrap();
    assert_eq!(pruned.pending.len(), 1);
    assert_eq!(pruned.stale.len(), 1);
    assert_eq!(pruned.stale[0].local_rel_path, "Artist/Album/Two.wav");
}

#[test]
fn local_track_serde_defaults_are_stable() {
    let track: LocalTrack = serde_json::from_str(r#"{"id":"lt_1","rel_path":"a.wav"}"#).unwrap();
    assert_eq!(track.title, "");
    assert!(!track.has_artwork);
    assert!(track.remote_track_id.is_none());
}
