CREATE TABLE IF NOT EXISTS track_clips (
    id TEXT PRIMARY KEY,
    track_ref TEXT NOT NULL,
    position_ms INTEGER NOT NULL,
    note TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_track_clips_ref
    ON track_clips(track_ref, position_ms);
