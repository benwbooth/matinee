-- Phase 7d: sports (Sportarr). Events are a league's episodes (season = year).
-- Sportarr's event id ("ev-2527268"), kept in file names as {sportarr-ev-…}.
ALTER TABLE episodes ADD COLUMN event_id TEXT;
-- ppv, fightnight, dwcs, other
ALTER TABLE episodes ADD COLUMN event_type TEXT;
-- Card parts wanted for this event ("Main Card"; "" = the whole event).
ALTER TABLE episodes ADD COLUMN monitored_parts TEXT;
-- Which part of an event a file is ("Main Card", part 3).
ALTER TABLE media_files ADD COLUMN part TEXT;
ALTER TABLE media_files ADD COLUMN part_number INTEGER;
-- League settings: parts and event types followed.
ALTER TABLE titles ADD COLUMN monitored_parts TEXT;
ALTER TABLE titles ADD COLUMN event_types TEXT;
