-- ffprobe results, cached per file (streams, duration).
ALTER TABLE media_files ADD COLUMN probe TEXT;
ALTER TABLE media_files ADD COLUMN duration_secs REAL;
-- "Always auto crop" per title and person.
ALTER TABLE watch_state ADD COLUMN auto_crop INTEGER NOT NULL DEFAULT 0;
