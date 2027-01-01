-- Sonarr's series type (standard, daily, anime) and anime's absolute episode
-- numbers, for searching anime sites the way they name releases.
ALTER TABLE titles ADD COLUMN series_type TEXT NOT NULL DEFAULT '';
ALTER TABLE episodes ADD COLUMN absolute INTEGER;
-- Log each indexer request and reply (secrets hidden) for fixing broken sites.
ALTER TABLE indexers ADD COLUMN debug INTEGER NOT NULL DEFAULT 0;
