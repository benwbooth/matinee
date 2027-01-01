-- Matinee's own indexers (Cardigann definitions run natively).
CREATE TABLE indexers (
    id INTEGER PRIMARY KEY,
    definition TEXT NOT NULL,
    name TEXT NOT NULL,
    enabled INTEGER NOT NULL DEFAULT 1,
    priority INTEGER NOT NULL DEFAULT 25,
    settings TEXT NOT NULL DEFAULT '{}',
    last_ok TEXT,
    last_error TEXT,
    failures INTEGER NOT NULL DEFAULT 0,
    disabled_until TEXT,
    created TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

-- Every search, for the indexer stats and history.
CREATE TABLE indexer_queries (
    id INTEGER PRIMARY KEY,
    indexer_id INTEGER NOT NULL REFERENCES indexers(id) ON DELETE CASCADE,
    at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    query TEXT NOT NULL,
    results INTEGER NOT NULL DEFAULT 0,
    ms INTEGER NOT NULL DEFAULT 0,
    error TEXT
);
CREATE INDEX indexer_queries_at ON indexer_queries (indexer_id, at);
