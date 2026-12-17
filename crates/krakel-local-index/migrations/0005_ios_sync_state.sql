CREATE TABLE IF NOT EXISTS ios_sync_state (
    device_udid TEXT NOT NULL,
    local_rel_path TEXT NOT NULL,
    flat_ios_filename TEXT NOT NULL,
    content_sha256 TEXT NOT NULL,
    synced_at TEXT,
    status TEXT NOT NULL DEFAULT '"pending"',
    PRIMARY KEY (device_udid, local_rel_path)
);
