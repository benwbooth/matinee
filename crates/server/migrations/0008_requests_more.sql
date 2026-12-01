-- Phase 5b: watchlist, issues, blocklist, Seerr-style quotas, notification
-- preferences.

-- Watchlist: catalog titles or titles found by Discover / lookup.
CREATE TABLE watchlist (
    id         INTEGER PRIMARY KEY,
    user_id    INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    title_id   INTEGER REFERENCES titles(id) ON DELETE CASCADE,
    kind       TEXT NOT NULL CHECK (kind IN ('movie', 'series')),
    tmdb_id    INTEGER,
    tvdb_id    INTEGER,
    imdb_id    TEXT,
    name       TEXT NOT NULL,
    year       INTEGER,
    poster     TEXT,
    added_at   TEXT NOT NULL
);
CREATE UNIQUE INDEX watchlist_title ON watchlist (user_id, title_id) WHERE title_id IS NOT NULL;
CREATE UNIQUE INDEX watchlist_tmdb ON watchlist (user_id, kind, tmdb_id) WHERE tmdb_id IS NOT NULL;
CREATE UNIQUE INDEX watchlist_imdb ON watchlist (user_id, imdb_id) WHERE imdb_id IS NOT NULL;

-- Problems someone reported with a title (no sound, wrong subtitles ...).
CREATE TABLE issues (
    id          INTEGER PRIMARY KEY,
    title_id    INTEGER NOT NULL REFERENCES titles(id) ON DELETE CASCADE,
    episode_id  INTEGER REFERENCES episodes(id) ON DELETE SET NULL,
    season      INTEGER,
    kind        TEXT NOT NULL CHECK (kind IN ('video', 'audio', 'subtitles', 'other')),
    status      TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'resolved')),
    created_by  INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL,
    resolved_by INTEGER REFERENCES users(id) ON DELETE SET NULL
);
CREATE INDEX issues_status ON issues (status, updated_at);

CREATE TABLE issue_comments (
    id         INTEGER PRIMARY KEY,
    issue_id   INTEGER NOT NULL REFERENCES issues(id) ON DELETE CASCADE,
    user_id    INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    body       TEXT NOT NULL,
    created_at TEXT NOT NULL
);

-- Titles that can't be requested (and that kids never see).
CREATE TABLE blocklist (
    id         INTEGER PRIMARY KEY,
    kind       TEXT NOT NULL CHECK (kind IN ('movie', 'series')),
    title_id   INTEGER REFERENCES titles(id) ON DELETE CASCADE,
    tmdb_id    INTEGER,
    tvdb_id    INTEGER,
    imdb_id    TEXT,
    name       TEXT NOT NULL,
    year       INTEGER,
    poster     TEXT,
    reason     TEXT NOT NULL DEFAULT '',
    added_by   INTEGER REFERENCES users(id) ON DELETE SET NULL,
    added_at   TEXT NOT NULL
);

-- Seerr-style quotas: N movies / N seasons per D days (NULL = the global default).
ALTER TABLE user_rules ADD COLUMN movie_limit INTEGER;
ALTER TABLE user_rules ADD COLUMN season_limit INTEGER;
ALTER TABLE user_rules ADD COLUMN quota_days INTEGER;
-- Which events someone gets notified about (JSON list; NULL = the default for their role).
ALTER TABLE user_rules ADD COLUMN notify_events TEXT;

-- Requests: where the download went, and retry bookkeeping.
ALTER TABLE requests ADD COLUMN source TEXT NOT NULL DEFAULT 'matinee';
ALTER TABLE requests ADD COLUMN attempts INTEGER NOT NULL DEFAULT 0;

-- Push subscriptions: which device, so people can tell them apart and remove one.
ALTER TABLE push_subscriptions ADD COLUMN label TEXT NOT NULL DEFAULT '';
