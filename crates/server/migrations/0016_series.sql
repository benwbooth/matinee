-- Phase 7f: Matinee looks after shows itself (the Sonarr cutover).
-- Whether new seasons of a show get monitored when they appear: all or none.
ALTER TABLE titles ADD COLUMN monitor_new TEXT NOT NULL DEFAULT 'all';
