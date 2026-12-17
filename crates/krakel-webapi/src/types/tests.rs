use super::*;

#[test]
fn profile_builds_collection_uri() {
    let profile = SpotifyProfile {
        id: "colin".into(),
        display_name: Some("Colin".into()),
        email: None,
        product: Some("premium".into()),
        country: Some("US".into()),
    };
    assert_eq!(profile.collection_uri(), "spotify:user:colin:collection");
}

#[test]
fn profile_prefers_account_id_and_tolerates_missing_fields() {
    let profile: SpotifyProfile =
        serde_json::from_str(r#"{"id":"legacy-id","account_id":"acct-42"}"#).unwrap();
    assert_eq!(profile.id, "acct-42");
    assert_eq!(profile.collection_uri(), "spotify:user:acct-42:collection");
    assert!(profile.product.is_none());
    assert!(profile.country.is_none());

    let fallback: SpotifyProfile = serde_json::from_str(r#"{"id":"legacy-id"}"#).unwrap();
    assert_eq!(fallback.id, "legacy-id");
}

#[test]
fn spotify_track_converts_to_model_track() {
    let raw = serde_json::json!({
        "id": "abc",
        "name": "Wockhardt",
        "duration_ms": 201000,
        "explicit": true,
        "artists": [{"id":"a1","name":"JACE!","uri":"spotify:artist:a1"}],
        "album": {"name":"Singles","uri":"spotify:album:al1","images":[{"url":"https://img/1.jpg"}]}
    });
    let spotify: SpotifyTrack = serde_json::from_value(raw).unwrap();
    let track = spotify.to_track().unwrap();
    assert_eq!(track.uri, "spotify:track:abc");
    assert_eq!(track.artist_line(), "JACE!");
    assert_eq!(track.album.as_deref(), Some("Singles"));
    assert_eq!(track.cover_url.as_deref(), Some("https://img/1.jpg"));
    assert!(track.is_explicit);
    assert_eq!(track.duration_ms, 201000);
}

#[test]
fn library_item_accepts_track_and_item_wrappers() {
    let legacy: LibraryItem = serde_json::from_str(
        r#"{"added_at":"2026-01-01T00:00:00Z","track":{"id":"t1","name":"A"}}"#,
    )
    .unwrap();
    assert_eq!(legacy.uri().as_deref(), Some("spotify:track:t1"));
    let newer: LibraryItem = serde_json::from_str(
        r#"{"added_at":"2026-01-01T00:00:00Z","item":{"id":"t2","name":"B"}}"#,
    )
    .unwrap();
    assert_eq!(newer.uri().as_deref(), Some("spotify:track:t2"));
}

#[test]
fn playlist_item_uses_track_or_item() {
    let entry: PlaylistItem = serde_json::from_str(
        r#"{"added_at":"2026-01-01T00:00:00Z","item":{"id":"p1","name":"C"}}"#,
    )
    .unwrap();
    assert_eq!(entry.best_track().unwrap().name, "C");
}
