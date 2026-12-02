-- Phase 9: subtitles for files on the drive (Bazarr's job).

-- Subtitle files next to the videos: found on the drive or saved by Matinee.
CREATE TABLE subtitle_files (
    id            INTEGER PRIMARY KEY,
    media_file_id INTEGER NOT NULL REFERENCES media_files(id) ON DELETE CASCADE,
    path          TEXT NOT NULL UNIQUE,
    -- 3-letter code (eng).
    language      TEXT NOT NULL,
    hi            INTEGER NOT NULL DEFAULT 0,
    forced        INTEGER NOT NULL DEFAULT 0,
    -- disk (found there), or where Matinee got it (opensubtitles, an add-on, extracted, upload)
    provider      TEXT NOT NULL DEFAULT 'disk',
    provider_id   TEXT,
    -- Bazarr's score, in %.
    score         INTEGER,
    release       TEXT NOT NULL DEFAULT '',
    manual        INTEGER NOT NULL DEFAULT 0,
    synced        INTEGER NOT NULL DEFAULT 0,
    added_at      TEXT NOT NULL
);
CREATE INDEX subtitle_files_media ON subtitle_files(media_file_id);

-- Subtitles never to take again.
CREATE TABLE subtitle_blacklist (
    id            INTEGER PRIMARY KEY,
    provider      TEXT NOT NULL,
    provider_id   TEXT NOT NULL,
    media_file_id INTEGER REFERENCES media_files(id) ON DELETE CASCADE,
    language      TEXT NOT NULL DEFAULT '',
    reason        TEXT NOT NULL DEFAULT '',
    at            TEXT NOT NULL,
    UNIQUE (provider, provider_id)
);

-- When each missing language was last looked for (searched less often the longer it's missing).
CREATE TABLE subtitle_searches (
    media_file_id INTEGER NOT NULL REFERENCES media_files(id) ON DELETE CASCADE,
    language      TEXT NOT NULL,
    forced        INTEGER NOT NULL DEFAULT 0,
    attempts      INTEGER NOT NULL DEFAULT 0,
    last_at       TEXT NOT NULL,
    PRIMARY KEY (media_file_id, language, forced)
);

-- The release a file came from (for matching subtitles to it).
ALTER TABLE file_downloads ADD COLUMN release TEXT NOT NULL DEFAULT '';

-- Calendar feeds (iCal / JSON): one private address per person.
CREATE TABLE calendar_feeds (
    user_id    INTEGER PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    token_hash TEXT NOT NULL UNIQUE,
    created_at TEXT NOT NULL,
    last_used  TEXT
);
