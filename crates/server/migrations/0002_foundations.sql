-- Settings changed from their defaults (key -> JSON value).
CREATE TABLE settings (
    key        TEXT PRIMARY KEY,
    value      TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    updated_by INTEGER REFERENCES users(id) ON DELETE SET NULL
);

CREATE TABLE tags (
    id         INTEGER PRIMARY KEY,
    name       TEXT NOT NULL UNIQUE COLLATE NOCASE,
    color      TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL
);

-- The one history log: every subsystem writes here.
CREATE TABLE events (
    id      INTEGER PRIMARY KEY,
    at      TEXT NOT NULL,
    kind    TEXT NOT NULL,
    level   TEXT NOT NULL CHECK (level IN ('info', 'warning', 'error')),
    source  TEXT NOT NULL,
    message TEXT NOT NULL,
    user_id INTEGER REFERENCES users(id) ON DELETE SET NULL,
    data    TEXT NOT NULL DEFAULT 'null'
);
CREATE INDEX events_at ON events(at);
CREATE INDEX events_kind ON events(kind);

-- Last outcome of each scheduled task, so the schedule survives restarts.
CREATE TABLE task_runs (
    name             TEXT PRIMARY KEY,
    last_started     TEXT,
    last_finished    TEXT,
    last_result      TEXT,
    last_message     TEXT,
    last_duration_ms INTEGER
);

CREATE TABLE api_tokens (
    id         INTEGER PRIMARY KEY,
    user_id    INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    name       TEXT NOT NULL,
    token_hash TEXT NOT NULL UNIQUE,
    created_at TEXT NOT NULL,
    last_used  TEXT
);
