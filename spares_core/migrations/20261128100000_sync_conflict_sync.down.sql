DROP TRIGGER IF EXISTS sync_conflict_insert;
DROP TRIGGER IF EXISTS sync_conflict_delete;

DELETE FROM grave WHERE kind = 'sync_conflict';
PRAGMA legacy_alter_table = ON;
CREATE TABLE "grave_old" (
    oid INTEGER NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('parser', 'tag', 'note', 'card', 'saved_search', 'review_log')),
    usn INTEGER NOT NULL,
    PRIMARY KEY (oid, kind)
) STRICT;
INSERT INTO "grave_old" (oid, kind, usn) SELECT oid, kind, usn FROM "grave";
DROP TABLE "grave";
ALTER TABLE "grave_old" RENAME TO "grave";
PRAGMA legacy_alter_table = OFF;
CREATE INDEX IF NOT EXISTS idx_grave_usn ON grave(usn);

DROP INDEX IF EXISTS idx_sync_conflict_usn;
ALTER TABLE sync_conflict DROP COLUMN replica;
ALTER TABLE sync_conflict DROP COLUMN usn;
