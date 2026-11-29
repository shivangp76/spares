-- Sync unresolved conflicts across replicas so they can be resolved on the server's web app
-- (or any other synced replica) as well as on the client that detected them.

ALTER TABLE sync_conflict ADD COLUMN usn INTEGER NOT NULL DEFAULT -1;
ALTER TABLE sync_conflict ADD COLUMN replica INTEGER;
CREATE INDEX IF NOT EXISTS idx_sync_conflict_usn ON sync_conflict(usn);

-- Widen `grave.kind` to allow `'sync_conflict'` so resolving a conflict propagates its deletion.
-- `legacy_alter_table = ON` skips re-validating existing triggers referencing `grave` while
-- `grave_new` is renamed into place.
PRAGMA legacy_alter_table = ON;
CREATE TABLE "grave_new" (
    oid INTEGER NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('parser', 'tag', 'note', 'card', 'saved_search', 'review_log', 'sync_conflict')),
    usn INTEGER NOT NULL,
    PRIMARY KEY (oid, kind)
) STRICT;
INSERT INTO "grave_new" (oid, kind, usn) SELECT oid, kind, usn FROM "grave";
DROP TABLE "grave";
ALTER TABLE "grave_new" RENAME TO "grave";
PRAGMA legacy_alter_table = OFF;
CREATE INDEX IF NOT EXISTS idx_grave_usn ON grave(usn);

-- Conflicts are immutable once created (only inserted on conflict and deleted on resolution),
-- so they record graves just like `review_log` and do not need `sync_base` snapshots.
CREATE TRIGGER IF NOT EXISTS sync_conflict_delete AFTER DELETE ON sync_conflict
WHEN NOT EXISTS (SELECT 1 FROM sync_applying)
BEGIN
    INSERT OR REPLACE INTO grave (oid, kind, usn) VALUES (OLD.id, 'sync_conflict', -1);
END;

CREATE TRIGGER IF NOT EXISTS sync_conflict_insert AFTER INSERT ON sync_conflict
WHEN NOT EXISTS (SELECT 1 FROM sync_applying)
BEGIN
    DELETE FROM grave WHERE kind = 'sync_conflict' AND oid = NEW.id;
END;
