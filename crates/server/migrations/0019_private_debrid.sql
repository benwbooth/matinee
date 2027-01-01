-- Cloud transfers started by an Incognito stream: removed from the debrid
-- service (and from Matinee) as soon as playback has its link.
ALTER TABLE debrid_downloads ADD COLUMN private INTEGER NOT NULL DEFAULT 0;
