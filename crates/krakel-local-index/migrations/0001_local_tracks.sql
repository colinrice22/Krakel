CREATE TABLE IF NOT EXISTS local_tracks (
    id TEXT PRIMARY KEY,
    rel_path TEXT NOT NULL UNIQUE,
    title TEXT NOT NULL,
    artists_json TEXT NOT NULL DEFAULT '[]',
    artist TEXT NOT NULL DEFAULT '',
    album TEXT,
    album_artist TEXT,
    track_no INTEGER,
    disc_no INTEGER,
    year INTEGER,
    duration_ms INTEGER NOT NULL DEFAULT 0,
    has_artwork INTEGER NOT NULL DEFAULT 0,
    content_sha256 TEXT NOT NULL DEFAULT '',
    mtime INTEGER NOT NULL DEFAULT 0,
    remote_track_id TEXT,
    remote_audio_url TEXT,
    norm_artist TEXT NOT NULL DEFAULT '',
    norm_title TEXT NOT NULL DEFAULT '',
    indexed_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_local_tracks_norm
    ON local_tracks(norm_artist, norm_title);

CREATE INDEX IF NOT EXISTS idx_local_tracks_sha
    ON local_tracks(content_sha256);

CREATE INDEX IF NOT EXISTS idx_local_tracks_remote
    ON local_tracks(remote_track_id);
