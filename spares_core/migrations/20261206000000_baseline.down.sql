-- Reverting the baseline would drop the whole collection, so it is refused. Restore a backup
-- instead.
CREATE TEMP TABLE baseline_guard (the_baseline_migration_can_not_be_reverted INTEGER NOT NULL);
INSERT INTO baseline_guard VALUES (NULL);
