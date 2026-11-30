-- Downloads Matinee makes through a debrid service (Premiumize). Only these
-- transfers are ever touched; others in the account (rdtclient's) are left alone.
CREATE TABLE debrid_downloads (
    id             INTEGER PRIMARY KEY,
    provider       TEXT NOT NULL,
    transfer_id    TEXT,
    folder_id      TEXT,
    file_id        TEXT,
    hash           TEXT,
    name           TEXT NOT NULL,
    src            TEXT NOT NULL,
    category       TEXT NOT NULL DEFAULT '',
    dest           TEXT NOT NULL,
    cloud_only     INTEGER NOT NULL DEFAULT 0,
    -- cloud (provider is fetching it), downloading (to disk), completed,
    -- in_cloud (finished, kept on the provider only), failed
    state          TEXT NOT NULL,
    paused         INTEGER NOT NULL DEFAULT 0,
    cloud_progress REAL NOT NULL DEFAULT 0,
    done_bytes     INTEGER NOT NULL DEFAULT 0,
    total_bytes    INTEGER NOT NULL DEFAULT 0,
    files          TEXT NOT NULL DEFAULT '[]',
    error          TEXT,
    attempts       INTEGER NOT NULL DEFAULT 1,
    created_at     TEXT NOT NULL,
    cloud_done_at  TEXT,
    completed_at   TEXT,
    cleanup_at     TEXT,
    cleaned        INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX debrid_state ON debrid_downloads(state);
