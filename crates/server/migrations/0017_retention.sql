-- Phase 8: clean-up (the janitor's retention rules) and the recycle bin.

-- Keep: never cleaned up, not even when space runs low (the apps' "keep" tag).
ALTER TABLE titles ADD COLUMN keep INTEGER NOT NULL DEFAULT 0;
-- Sports: delete event files this many days after the event (Sportarr's
-- per-league retention; 0 = only the watched rules).
ALTER TABLE titles ADD COLUMN delete_after_days INTEGER NOT NULL DEFAULT 0;

-- Which download each library file came from, so the download goes once no
-- file needs it (a season pack stays while any of its episodes is kept).
CREATE TABLE file_downloads (
    path         TEXT NOT NULL,
    -- Lower-case info hash.
    hash         TEXT NOT NULL,
    -- qbittorrent, premiumize (Matinee's own) or rdtclient (from before)
    client       TEXT NOT NULL,
    category     TEXT NOT NULL DEFAULT '',
    -- Debrid downloads: the folder or file on the drive (qBittorrent's comes live).
    content_path TEXT,
    -- When the download started (debrid; qBittorrent's comes live).
    added_at     TEXT,
    -- sonarr, radarr, sportarr or matinee
    source       TEXT NOT NULL,
    at           TEXT NOT NULL,
    PRIMARY KEY (path, hash)
);
CREATE INDEX file_downloads_hash ON file_downloads(hash);

-- Each clean-up pass, newest last; the report is a CleanupReport.
CREATE TABLE cleanup_passes (
    id          INTEGER PRIMARY KEY,
    started_at  TEXT NOT NULL,
    finished_at TEXT,
    ok          INTEGER NOT NULL DEFAULT 0,
    error       TEXT,
    report      TEXT NOT NULL DEFAULT '{}'
);

-- Files moved aside instead of deleted, until purge_at.
CREATE TABLE recycle_bin (
    id          INTEGER PRIMARY KEY,
    path        TEXT NOT NULL,
    bin_path    TEXT NOT NULL,
    size        INTEGER NOT NULL DEFAULT 0,
    title_id    INTEGER REFERENCES titles(id) ON DELETE SET NULL,
    episode_id  INTEGER REFERENCES episodes(id) ON DELETE SET NULL,
    -- The media_files row, to put back on restore.
    file        TEXT NOT NULL DEFAULT '{}',
    reason      TEXT NOT NULL,
    deleted_at  TEXT NOT NULL,
    purge_at    TEXT NOT NULL
);
