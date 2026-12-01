-- Phase 7b: monitoring and grabbing (shadow mode first).

-- Other names a title goes by (Sonarr's and Radarr's alternate titles), normalized.
CREATE TABLE title_aliases (
    title_id INTEGER NOT NULL REFERENCES titles(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    norm TEXT NOT NULL,
    -- Scene season the name is for (some shows are named per season).
    season INTEGER,
    PRIMARY KEY (title_id, norm)
);
CREATE INDEX title_aliases_norm ON title_aliases(norm);

-- When a wanted episode or movie was last searched for ('e:ID' / 't:ID').
CREATE TABLE acquire_searched (
    target TEXT PRIMARY KEY,
    last_search TEXT NOT NULL,
    searches INTEGER NOT NULL DEFAULT 1
);

-- What Matinee would grab (shadow) or grabbed, and what the app grabbed for
-- the same thing, side by side.
CREATE TABLE acquire_decisions (
    id INTEGER PRIMARY KEY,
    at TEXT NOT NULL,
    title_id INTEGER NOT NULL REFERENCES titles(id) ON DELETE CASCADE,
    -- JSON list of episode ids (empty for a movie).
    episode_ids TEXT NOT NULL DEFAULT '[]',
    -- rss or search
    via TEXT NOT NULL,
    -- shadow, grabbed, failed
    action TEXT NOT NULL,
    -- missing or upgrade
    reason TEXT NOT NULL,
    release_title TEXT NOT NULL,
    indexer_id INTEGER,
    indexer TEXT NOT NULL DEFAULT '',
    quality TEXT NOT NULL DEFAULT '',
    score INTEGER NOT NULL DEFAULT 0,
    cached INTEGER NOT NULL DEFAULT 0,
    size INTEGER NOT NULL DEFAULT 0,
    seeders INTEGER,
    -- JSON SourceRef, to grab it later.
    link TEXT NOT NULL DEFAULT '{}',
    candidates INTEGER NOT NULL DEFAULT 0,
    -- What the app grabbed for it.
    arr_title TEXT,
    arr_quality TEXT,
    arr_score INTEGER,
    arr_at TEXT,
    -- same, better, worse, equal, matinee_only (nothing from the app yet)
    verdict TEXT NOT NULL DEFAULT 'matinee_only',
    message TEXT,
    UNIQUE (title_id, episode_ids, release_title)
);
CREATE INDEX acquire_decisions_at ON acquire_decisions(at);

-- Grabs Sonarr/Radarr/Sportarr made (from their history), for the comparison.
CREATE TABLE arr_grabs (
    id INTEGER PRIMARY KEY,
    app TEXT NOT NULL,
    history_id INTEGER NOT NULL,
    at TEXT NOT NULL,
    title_id INTEGER REFERENCES titles(id) ON DELETE CASCADE,
    episode_ids TEXT NOT NULL DEFAULT '[]',
    release_title TEXT NOT NULL,
    quality TEXT NOT NULL DEFAULT '',
    score INTEGER,
    indexer TEXT NOT NULL DEFAULT '',
    -- Linked to a Matinee decision.
    decision_id INTEGER REFERENCES acquire_decisions(id) ON DELETE SET NULL,
    UNIQUE (app, history_id)
);

-- The file that holds an episode (one file can hold several: "S01E01-E02").
ALTER TABLE episodes ADD COLUMN file_path TEXT;
-- Radarr's minimum availability: announced, inCinemas or released.
ALTER TABLE titles ADD COLUMN min_availability TEXT NOT NULL DEFAULT 'released';
