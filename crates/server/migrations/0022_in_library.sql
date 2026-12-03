-- "Your library" is what someone chose to add (Add / an approved request:
-- monitored) or what came with files. Titles opened from Search or Discover
-- are only looked up (so their page can show, and streams can play): they
-- stay out of the library until Add.
ALTER TABLE titles ADD COLUMN in_library INTEGER NOT NULL DEFAULT 1;

-- Those looked-up titles so far: made by Matinee itself (its timestamps
-- carry +00:00; imports from Sonarr/Radarr end in Z), never monitored, no files.
UPDATE titles SET in_library = 0
WHERE monitored = 0
  AND added_at LIKE '%+00:00'
  AND NOT EXISTS (SELECT 1 FROM media_files f WHERE f.title_id = titles.id);
