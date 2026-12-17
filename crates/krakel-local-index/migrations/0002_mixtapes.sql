CREATE TABLE IF NOT EXISTS mixtapes (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS mixtape_items (
    mixtape_id TEXT NOT NULL REFERENCES mixtapes(id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    item_kind TEXT NOT NULL CHECK (item_kind IN ('spotify_uri', 'local_track_id')),
    item_value TEXT NOT NULL,
    PRIMARY KEY (mixtape_id, position)
);

CREATE INDEX IF NOT EXISTS idx_mixtape_items_mix
    ON mixtape_items(mixtape_id, position);
