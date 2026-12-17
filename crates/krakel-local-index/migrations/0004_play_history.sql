CREATE TABLE IF NOT EXISTS play_history (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    track_ref TEXT NOT NULL,
    source TEXT NOT NULL,
    title TEXT NOT NULL,
    artist TEXT NOT NULL,
    album TEXT NOT NULL,
    duration_ms INTEGER NOT NULL DEFAULT 0,
    played_ms INTEGER NOT NULL DEFAULT 0,
    played_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_play_history_at
    ON play_history(played_at);

CREATE INDEX IF NOT EXISTS idx_play_history_ref
    ON play_history(track_ref);
