mod common;

use common::local_track;
use krakel_local_index::{LibraryStore, LocalTrack};
use krakel_model::{Mixtape, MixtapeItem, Track, TrackClip};

#[tokio::test]
async fn mixtape_crud_reorder_and_krakel_roundtrip() {
    let store = LibraryStore::open_in_memory().await.unwrap();
    let created = store.create_mixtape("mix-1", "Late Night").await.unwrap();
    assert_eq!(created.id, "mix-1");
    assert!(created.is_empty());
    assert!(store.create_mixtape("mix-1", "Duplicate").await.is_err());

    store
        .add_mixtape_item(
            "mix-1",
            &MixtapeItem::SpotifyUri("spotify:track:one".into()),
        )
        .await
        .unwrap();
    store
        .add_mixtape_item("mix-1", &MixtapeItem::LocalTrackId("lt_42".into()))
        .await
        .unwrap();
    let loaded = store.get_mixtape("mix-1").await.unwrap().unwrap();
    assert_eq!(loaded.len(), 2);
    assert_eq!(
        loaded.items[0],
        MixtapeItem::SpotifyUri("spotify:track:one".into())
    );
    assert_eq!(loaded.items[1], MixtapeItem::LocalTrackId("lt_42".into()));

    assert!(store.move_mixtape_item("mix-1", 1, 0).await.unwrap());
    let reordered = store.get_mixtape("mix-1").await.unwrap().unwrap();
    assert_eq!(
        reordered.items[0],
        MixtapeItem::LocalTrackId("lt_42".into())
    );
    assert_eq!(
        reordered.items[1],
        MixtapeItem::SpotifyUri("spotify:track:one".into())
    );

    assert!(store
        .reorder_mixtape("mix-1", &reordered.items)
        .await
        .unwrap());
    assert!(store.rename_mixtape("mix-1", "Renamed").await.unwrap());
    assert_eq!(
        store.get_mixtape("mix-1").await.unwrap().unwrap().name,
        "Renamed"
    );

    let json = store.export_krakel("mix-1").await.unwrap();
    assert!(json.contains("krakel.mixtape"));
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("late.krakel");
    std::fs::write(&path, &json).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();

    let imported = store.import_krakel(&text, Some("mix-2")).await.unwrap();
    assert_eq!(imported.id, "mix-2");
    assert_eq!(imported.name, "Renamed");
    assert_eq!(imported.items.len(), 2);
    let stored_import = store.get_mixtape("mix-2").await.unwrap().unwrap();
    assert_eq!(stored_import, imported);
    assert_eq!(store.list_mixtapes().await.unwrap().len(), 2);

    assert!(store.remove_mixtape_item("mix-1", 0).await.unwrap());
    assert_eq!(store.get_mixtape("mix-1").await.unwrap().unwrap().len(), 1);
    assert!(store.delete_mixtape("mix-1").await.unwrap());
    assert!(store.get_mixtape("mix-1").await.unwrap().is_none());
    assert!(store
        .save_mixtape(&Mixtape::new("mix-3", "Saved"))
        .await
        .is_ok());
}

#[tokio::test]
async fn clip_crud_and_track_ordering() {
    let store = LibraryStore::open_in_memory().await.unwrap();
    let later = TrackClip::new(
        "c2",
        "spotify:track:one",
        20_000,
        "Drop",
        "2026-12-17T00:00:02Z",
    );
    let earlier = TrackClip::new(
        "c1",
        "spotify:track:one",
        5_000,
        "Intro",
        "2026-12-17T00:00:01Z",
    );
    let other = TrackClip::new("c3", "local:lt_42", 1_000, "Other", "2026-12-17T00:00:03Z");
    store.create_clip(&later).await.unwrap();
    store.create_clip(&earlier).await.unwrap();
    store.create_clip(&other).await.unwrap();

    let clips = store
        .list_clips_for_track("spotify:track:one")
        .await
        .unwrap();
    assert_eq!(
        clips
            .iter()
            .map(|clip| clip.id.as_str())
            .collect::<Vec<_>>(),
        vec!["c1", "c2"]
    );
    assert_eq!(store.get_clip("c2").await.unwrap().unwrap(), later);
    assert_eq!(store.list_clips().await.unwrap().len(), 3);

    let mut edited = earlier.clone();
    edited.position_ms = 6_500;
    edited.note = "Intro v2".into();
    assert!(store.update_clip(&edited).await.unwrap());
    assert_eq!(store.get_clip("c1").await.unwrap().unwrap(), edited);

    assert!(store.delete_clip("c2").await.unwrap());
    assert!(!store.delete_clip("c2").await.unwrap());
    assert!(store.get_clip("c2").await.unwrap().is_none());
}

fn sample_track(id: &str, rel_path: &str, title: &str, artist: &str) -> LocalTrack {
    local_track(id, rel_path, title, artist)
}

#[tokio::test]
async fn smart_match_normalizes_artist_title_and_punctuation() {
    let store = LibraryStore::open_in_memory().await.unwrap();
    store
        .upsert_local_track(&sample_track(
            "lt_1",
            "JACE!/Wockhardt.wav",
            "Wockhardt",
            "JACE!",
        ))
        .await
        .unwrap();
    store
        .upsert_local_track(&sample_track(
            "lt_2",
            "Band/Don't Stop.wav",
            "Don't Stop",
            "The Band",
        ))
        .await
        .unwrap();

    let matched = store
        .find_local_match("JACE! (feat. Guest)", "Wockhardt (Official Audio)")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(matched.id, "lt_1");

    let case_match = store
        .find_local_match("  THE   BAND ", "DON'T STOP! [Official Video]")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(case_match.id, "lt_2");

    let spotify = Track::new(
        "spotify:track:unavailable",
        "Wockhardt (Official Audio)",
        vec!["JACE!".into()],
    );
    let from_track = store
        .find_local_match_for_track(&spotify)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(from_track.id, "lt_1");

    assert!(store
        .find_local_match("Different Artist", "Wockhardt")
        .await
        .unwrap()
        .is_none());
    assert!(store
        .find_local_match("JACE!", "Unknown Song")
        .await
        .unwrap()
        .is_none());
}
