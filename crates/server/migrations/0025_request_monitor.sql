-- Watch/monitor scope chosen when requesting a show (all, latest, future, none, or empty for default).
ALTER TABLE requests ADD COLUMN monitor TEXT NOT NULL DEFAULT '';
