-- Phase 7a: the decision engine's rules.
CREATE TABLE quality_defs (
    name TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    source TEXT NOT NULL,
    resolution INTEGER NOT NULL,
    min_mb_min REAL NOT NULL DEFAULT 0,
    preferred_mb_min REAL,
    max_mb_min REAL,
    rank INTEGER NOT NULL
);

CREATE TABLE custom_formats (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL UNIQUE,
    include_in_rename INTEGER NOT NULL DEFAULT 0,
    conditions TEXT NOT NULL DEFAULT '[]'
);

CREATE TABLE quality_profiles (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL UNIQUE,
    kind TEXT NOT NULL DEFAULT 'any',
    upgrade_allowed INTEGER NOT NULL DEFAULT 1,
    cutoff TEXT NOT NULL DEFAULT '',
    min_format_score INTEGER NOT NULL DEFAULT 0,
    cutoff_format_score INTEGER NOT NULL DEFAULT 0,
    min_upgrade_format_score INTEGER NOT NULL DEFAULT 1,
    -- [{name, qualities: [..], allowed}], lowest first
    items TEXT NOT NULL DEFAULT '[]',
    -- [[format id, score], ...]
    scores TEXT NOT NULL DEFAULT '[]'
);

CREATE TABLE release_profiles (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    enabled INTEGER NOT NULL DEFAULT 1,
    required TEXT NOT NULL DEFAULT '[]',
    ignored TEXT NOT NULL DEFAULT '[]',
    tags TEXT NOT NULL DEFAULT '[]'
);

-- Per-title profile (NULL: the default for its kind).
ALTER TABLE titles ADD COLUMN quality_profile_id INTEGER REFERENCES quality_profiles(id) ON DELETE SET NULL;
