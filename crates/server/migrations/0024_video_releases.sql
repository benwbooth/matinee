-- Discover's "On video" badge and filter: when each movie first came out on
-- digital or disc (TMDB release types 4 and 5, any country), looked up once
-- and re-checked daily until it's out. released NULL = none known yet.
CREATE TABLE video_releases (
    tmdb_id INTEGER PRIMARY KEY,
    released TEXT,
    checked_at TEXT NOT NULL
);
