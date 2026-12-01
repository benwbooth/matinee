-- Family mode and requests.

-- A title's minimum age, from its certification (US film, US TV, and the
-- European age numbers the metadata sometimes carries). NULL = unrated.
ALTER TABLE titles ADD COLUMN age INTEGER;

-- Kept in step with the certification by triggers (the importers just write certification).
CREATE TRIGGER titles_age_insert AFTER INSERT ON titles BEGIN
    UPDATE titles SET age = (
        CASE
            WHEN upper(trim(NEW.certification)) IN ('G', 'U', 'TV-Y', 'TV-G', 'ALL', '0', 'E') THEN 0
            WHEN upper(trim(NEW.certification)) IN ('TV-Y7', 'TV-Y7-FV', '7') THEN 7
            WHEN upper(trim(NEW.certification)) IN ('PG', 'TV-PG') THEN 8
            WHEN upper(trim(NEW.certification)) IN ('PG-13', '12A') THEN 13
            WHEN upper(trim(NEW.certification)) IN ('TV-14') THEN 14
            WHEN upper(trim(NEW.certification)) IN ('R', 'TV-MA', 'NC-17', 'X') THEN 18
            WHEN CAST(replace(replace(trim(NEW.certification), '-', ''), '+', '') AS INTEGER) BETWEEN 1 AND 21
                THEN CAST(replace(replace(trim(NEW.certification), '-', ''), '+', '') AS INTEGER)
            ELSE NULL
        END
    ) WHERE id = NEW.id;
END;

CREATE TRIGGER titles_age_update AFTER UPDATE OF certification ON titles BEGIN
    UPDATE titles SET age = (
        CASE
            WHEN upper(trim(NEW.certification)) IN ('G', 'U', 'TV-Y', 'TV-G', 'ALL', '0', 'E') THEN 0
            WHEN upper(trim(NEW.certification)) IN ('TV-Y7', 'TV-Y7-FV', '7') THEN 7
            WHEN upper(trim(NEW.certification)) IN ('PG', 'TV-PG') THEN 8
            WHEN upper(trim(NEW.certification)) IN ('PG-13', '12A') THEN 13
            WHEN upper(trim(NEW.certification)) IN ('TV-14') THEN 14
            WHEN upper(trim(NEW.certification)) IN ('R', 'TV-MA', 'NC-17', 'X') THEN 18
            WHEN CAST(replace(replace(trim(NEW.certification), '-', ''), '+', '') AS INTEGER) BETWEEN 1 AND 21
                THEN CAST(replace(replace(trim(NEW.certification), '-', ''), '+', '') AS INTEGER)
            ELSE NULL
        END
    ) WHERE id = NEW.id;
END;

UPDATE titles SET certification = certification;

-- Per-person rules (kids mostly; quotas and approving apply to adults too).
CREATE TABLE user_rules (
    user_id        INTEGER PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    -- Kids: titles rated up to this age are allowed without asking (NULL: only approved ones).
    max_age        INTEGER,
    allow_unrated  INTEGER NOT NULL DEFAULT 0,
    -- JSON arrays of genre names.
    allowed_genres TEXT NOT NULL DEFAULT '[]',
    blocked_genres TEXT NOT NULL DEFAULT '[]',
    -- Also allow what's approved for this (older) sibling.
    inherit_from   INTEGER REFERENCES users(id) ON DELETE SET NULL,
    -- Not-allowed titles: 1 = shown locked with a Request button, 0 = hidden.
    show_locked    INTEGER NOT NULL DEFAULT 1,
    -- JSON {"weekday": ["07:00", "20:00"], "weekend": ["08:00", "21:00"]}; '{}' = any time.
    hours          TEXT NOT NULL DEFAULT '{}',
    -- Requests per rolling week (NULL = no limit).
    weekly_requests INTEGER,
    -- Adults: their requests go through without waiting for approval.
    auto_approve   INTEGER NOT NULL DEFAULT 0,
    -- Adults: may approve kids' requests.
    can_approve    INTEGER NOT NULL DEFAULT 0
);

-- What a parent has allowed. user_id NULL = every kid. season NULL = whole title.
CREATE TABLE grants (
    id         INTEGER PRIMARY KEY,
    user_id    INTEGER REFERENCES users(id) ON DELETE CASCADE,
    title_id   INTEGER NOT NULL REFERENCES titles(id) ON DELETE CASCADE,
    season     INTEGER,
    -- Time-limited approvals ("for 24 hours").
    until      TEXT,
    granted_by INTEGER REFERENCES users(id) ON DELETE SET NULL,
    granted_at TEXT NOT NULL,
    request_id INTEGER
);
CREATE INDEX grants_title ON grants (title_id, user_id);

CREATE TABLE requests (
    id          INTEGER PRIMARY KEY,
    user_id     INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    -- In the catalog already, or (for new titles) what the lookup found.
    title_id    INTEGER REFERENCES titles(id) ON DELETE SET NULL,
    kind        TEXT NOT NULL CHECK (kind IN ('movie', 'series')),
    tmdb_id     INTEGER,
    tvdb_id     INTEGER,
    imdb_id     TEXT,
    name        TEXT NOT NULL,
    year        INTEGER,
    poster      TEXT,
    overview    TEXT NOT NULL DEFAULT '',
    certification TEXT NOT NULL DEFAULT '',
    -- JSON array of season numbers ([] = all / not a series).
    seasons     TEXT NOT NULL DEFAULT '[]',
    note        TEXT NOT NULL DEFAULT '',
    status      TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'approved', 'denied', 'available', 'failed')),
    -- Approving also downloads it.
    follow      INTEGER NOT NULL DEFAULT 0,
    reason      TEXT NOT NULL DEFAULT '',
    decided_by  INTEGER REFERENCES users(id) ON DELETE SET NULL,
    decided_at  TEXT,
    created_at  TEXT NOT NULL,
    -- Secret for the notification buttons (approve/deny without signing in).
    action_token TEXT NOT NULL
);
CREATE INDEX requests_status ON requests (status, created_at);
CREATE INDEX requests_user ON requests (user_id, created_at);

CREATE TABLE push_subscriptions (
    id         INTEGER PRIMARY KEY,
    user_id    INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    endpoint   TEXT NOT NULL UNIQUE,
    p256dh     TEXT NOT NULL,
    auth       TEXT NOT NULL,
    created_at TEXT NOT NULL
);

-- What was watched, when, on which device (the parent's activity page).
CREATE TABLE plays (
    id         INTEGER PRIMARY KEY,
    user_id    INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    title_id   INTEGER REFERENCES titles(id) ON DELETE SET NULL,
    episode_id INTEGER REFERENCES episodes(id) ON DELETE SET NULL,
    device     TEXT NOT NULL DEFAULT '',
    started_at TEXT NOT NULL,
    last_seen  TEXT NOT NULL,
    position   REAL NOT NULL DEFAULT 0
);
CREATE INDEX plays_user ON plays (user_id, started_at);
