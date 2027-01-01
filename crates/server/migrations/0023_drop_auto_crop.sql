-- Auto Crop is a press in every player, not a setting (2026-12-04): the
-- per-title "always auto crop" choice is gone.
ALTER TABLE watch_state DROP COLUMN auto_crop;
