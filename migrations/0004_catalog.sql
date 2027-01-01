-- The catalog: one row per movie, series or sports league, whatever the
-- source. External IDs tie it to TMDB/TVDB/IMDb/Sportarr and to the old apps.
CREATE TABLE titles (
    id            INTEGER PRIMARY KEY,
    kind          TEXT NOT NULL CHECK (kind IN ('movie', 'series', 'sports')),
    title         TEXT NOT NULL,
    sort_title    TEXT NOT NULL,
    original_title TEXT,
    year          INTEGER,
    overview      TEXT NOT NULL DEFAULT '',
    status        TEXT NOT NULL DEFAULT '',
    certification TEXT NOT NULL DEFAULT '',
    runtime       INTEGER NOT NULL DEFAULT 0,
    genres        TEXT NOT NULL DEFAULT '[]',
    studio        TEXT NOT NULL DEFAULT '',
    rating        REAL,
    first_aired   TEXT,
    last_aired    TEXT,
    release_digital TEXT,
    release_physical TEXT,
    in_cinemas    TEXT,
    path          TEXT,
    monitored     INTEGER NOT NULL DEFAULT 0,
    poster        TEXT,
    fanart        TEXT,
    banner        TEXT,
    logo          TEXT,
    trailer       TEXT,
    added_at      TEXT NOT NULL,
    updated_at    TEXT NOT NULL,
    -- Which app it came from, and its id there (for re-imports).
    source        TEXT NOT NULL,
    source_id     INTEGER NOT NULL,
    UNIQUE (source, source_id)
);
CREATE INDEX titles_kind ON titles(kind, sort_title);

CREATE TABLE external_ids (
    title_id INTEGER NOT NULL REFERENCES titles(id) ON DELETE CASCADE,
    kind     TEXT NOT NULL,
    value    TEXT NOT NULL,
    PRIMARY KEY (kind, value, title_id)
);
CREATE INDEX external_ids_title ON external_ids(title_id);

CREATE TABLE episodes (
    id         INTEGER PRIMARY KEY,
    title_id   INTEGER NOT NULL REFERENCES titles(id) ON DELETE CASCADE,
    season     INTEGER NOT NULL,
    number     INTEGER NOT NULL,
    name       TEXT NOT NULL DEFAULT '',
    overview   TEXT NOT NULL DEFAULT '',
    air_date   TEXT,
    air_date_utc TEXT,
    runtime    INTEGER NOT NULL DEFAULT 0,
    monitored  INTEGER NOT NULL DEFAULT 0,
    source_id  INTEGER NOT NULL,
    UNIQUE (title_id, source_id)
);
CREATE INDEX episodes_title ON episodes(title_id, season, number);
CREATE INDEX episodes_air ON episodes(air_date_utc);

-- Media files on disk.
CREATE TABLE media_files (
    id          INTEGER PRIMARY KEY,
    title_id    INTEGER REFERENCES titles(id) ON DELETE SET NULL,
    episode_id  INTEGER REFERENCES episodes(id) ON DELETE SET NULL,
    path        TEXT NOT NULL UNIQUE,
    size        INTEGER NOT NULL DEFAULT 0,
    quality     TEXT NOT NULL DEFAULT '',
    resolution  TEXT NOT NULL DEFAULT '',
    video_codec TEXT NOT NULL DEFAULT '',
    audio_codec TEXT NOT NULL DEFAULT '',
    audio_channels REAL,
    hdr         TEXT NOT NULL DEFAULT '',
    languages   TEXT NOT NULL DEFAULT '',
    subtitles   TEXT NOT NULL DEFAULT '',
    duration    TEXT NOT NULL DEFAULT '',
    release_group TEXT NOT NULL DEFAULT '',
    added_at    TEXT NOT NULL,
    -- Seen on disk by the last scan.
    present     INTEGER NOT NULL DEFAULT 1
);
CREATE INDEX media_files_title ON media_files(title_id);
CREATE INDEX media_files_episode ON media_files(episode_id);

CREATE TABLE people (
    id        INTEGER PRIMARY KEY,
    name      TEXT NOT NULL,
    image     TEXT,
    -- Jellyfin person id, TMDB id...
    source_key TEXT NOT NULL UNIQUE
);

CREATE TABLE credits (
    title_id  INTEGER NOT NULL REFERENCES titles(id) ON DELETE CASCADE,
    person_id INTEGER NOT NULL REFERENCES people(id) ON DELETE CASCADE,
    role      TEXT NOT NULL,
    character TEXT NOT NULL DEFAULT '',
    ord       INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (title_id, person_id, role, character)
);

CREATE TABLE collections (
    id         INTEGER PRIMARY KEY,
    name       TEXT NOT NULL,
    overview   TEXT NOT NULL DEFAULT '',
    poster     TEXT,
    source_key TEXT NOT NULL UNIQUE
);

CREATE TABLE collection_titles (
    collection_id INTEGER NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
    title_id      INTEGER NOT NULL REFERENCES titles(id) ON DELETE CASCADE,
    PRIMARY KEY (collection_id, title_id)
);

-- Per-person watch state, for movies and episodes.
CREATE TABLE watch_state (
    user_id      INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    title_id     INTEGER REFERENCES titles(id) ON DELETE CASCADE,
    episode_id   INTEGER REFERENCES episodes(id) ON DELETE CASCADE,
    played       INTEGER NOT NULL DEFAULT 0,
    position     INTEGER NOT NULL DEFAULT 0,
    play_count   INTEGER NOT NULL DEFAULT 0,
    last_played  TEXT,
    favorite     INTEGER NOT NULL DEFAULT 0,
    CHECK ((title_id IS NULL) != (episode_id IS NULL))
);
CREATE UNIQUE INDEX watch_state_title ON watch_state(user_id, title_id) WHERE title_id IS NOT NULL;
CREATE UNIQUE INDEX watch_state_episode ON watch_state(user_id, episode_id) WHERE episode_id IS NOT NULL;
