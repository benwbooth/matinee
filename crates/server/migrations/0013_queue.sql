-- Phase 7c: Matinee's own downloads, from grab to import. Nothing here ever
-- waits for a person: whatever fails is blocklisted and searched for again.
CREATE TABLE acquire_downloads (
    id INTEGER PRIMARY KEY,
    decision_id INTEGER REFERENCES acquire_decisions(id) ON DELETE SET NULL,
    title_id INTEGER NOT NULL REFERENCES titles(id) ON DELETE CASCADE,
    episode_ids TEXT NOT NULL DEFAULT '[]',
    release_title TEXT NOT NULL,
    indexer_id INTEGER,
    quality TEXT NOT NULL DEFAULT '',
    -- qbittorrent or premiumize
    route TEXT NOT NULL,
    hash TEXT,
    -- downloading, importing, imported, failed
    state TEXT NOT NULL DEFAULT 'downloading',
    progress REAL NOT NULL DEFAULT 0,
    message TEXT,
    -- When it last stopped moving (stalled), or first failed to import (grace).
    stalled_since TEXT,
    failed_since TEXT,
    path TEXT,
    added_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    imported_at TEXT
);
CREATE INDEX acquire_downloads_state ON acquire_downloads(state);

-- Releases never to take again (for this title), and why.
CREATE TABLE release_blocklist (
    id INTEGER PRIMARY KEY,
    title_id INTEGER REFERENCES titles(id) ON DELETE CASCADE,
    episode_ids TEXT NOT NULL DEFAULT '[]',
    release_title TEXT NOT NULL,
    norm TEXT NOT NULL,
    hash TEXT,
    indexer_id INTEGER,
    reason TEXT NOT NULL,
    at TEXT NOT NULL
);
CREATE INDEX release_blocklist_title ON release_blocklist(title_id);
CREATE INDEX release_blocklist_hash ON release_blocklist(hash);
