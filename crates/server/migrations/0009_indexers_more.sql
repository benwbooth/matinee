-- Phase 6: per-indexer flags, limits and seeding goals (Prowlarr's per-indexer
-- settings and sync profiles), kept sign-in cookies, and richer query history.
ALTER TABLE indexers ADD COLUMN rss INTEGER NOT NULL DEFAULT 1;
ALTER TABLE indexers ADD COLUMN auto_search INTEGER NOT NULL DEFAULT 1;
ALTER TABLE indexers ADD COLUMN interactive INTEGER NOT NULL DEFAULT 1;
ALTER TABLE indexers ADD COLUMN min_seeders INTEGER NOT NULL DEFAULT 1;
ALTER TABLE indexers ADD COLUMN seed_ratio REAL;
-- Minutes.
ALTER TABLE indexers ADD COLUMN seed_time INTEGER;
ALTER TABLE indexers ADD COLUMN pack_seed_time INTEGER;
ALTER TABLE indexers ADD COLUMN query_limit INTEGER;
ALTER TABLE indexers ADD COLUMN grab_limit INTEGER;
-- 'day' or 'hour'.
ALTER TABLE indexers ADD COLUMN limit_unit TEXT NOT NULL DEFAULT 'day';
ALTER TABLE indexers ADD COLUMN prefer_magnet INTEGER NOT NULL DEFAULT 1;
-- JSON array of tag names.
ALTER TABLE indexers ADD COLUMN tags TEXT NOT NULL DEFAULT '[]';
-- Cookies from Matinee's own sign-in (kept across restarts).
ALTER TABLE indexers ADD COLUMN session_cookies TEXT;
ALTER TABLE indexers ADD COLUMN session_at TEXT;
-- When it last started failing (for "unavailable for more than 6 hours").
ALTER TABLE indexers ADD COLUMN failing_since TEXT;
ALTER TABLE indexers ADD COLUMN long_fail_told INTEGER NOT NULL DEFAULT 0;

-- search, rss, test, grab, login
ALTER TABLE indexer_queries ADD COLUMN kind TEXT NOT NULL DEFAULT 'search';
-- stream, manual, sonarr, radarr, sportarr, torznab, test ...
ALTER TABLE indexer_queries ADD COLUMN source TEXT NOT NULL DEFAULT '';
-- JSON: the parameters sent (mode, ids, season, episode, categories).
ALTER TABLE indexer_queries ADD COLUMN params TEXT NOT NULL DEFAULT '{}';
-- For grabs: the release title.
ALTER TABLE indexer_queries ADD COLUMN title TEXT;
CREATE INDEX indexer_queries_kind ON indexer_queries (kind, at);

-- Which Sonarr / Radarr / Sportarr indexers Matinee replaced, to switch back.
CREATE TABLE arr_switch (
    id INTEGER PRIMARY KEY,
    app TEXT NOT NULL,
    arr_indexer_id INTEGER NOT NULL,
    before TEXT NOT NULL,
    matinee_indexer_id INTEGER,
    -- 1 when Matinee added it (switch back deletes it).
    added INTEGER NOT NULL DEFAULT 0,
    at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    UNIQUE (app, arr_indexer_id)
);
