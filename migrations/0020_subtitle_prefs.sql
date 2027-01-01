-- Each person's subtitles: shown by default or not, and in which language
-- (ISO 639-2, "eng"). Players start every video with them.
ALTER TABLE users ADD COLUMN subtitles TEXT NOT NULL DEFAULT 'off';
ALTER TABLE users ADD COLUMN subtitle_language TEXT NOT NULL DEFAULT '';
