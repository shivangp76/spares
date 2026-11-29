-- Widen `sync_device.replica` to match `ID_STEP = 64` (`Replica::MAX = 63`), allowing up to 29
-- offline browser/secondary devices (`2..=30`) and room for future replicas without rebuilding
-- the table after 1.0.

CREATE TABLE "sync_device_new" (
    replica INTEGER PRIMARY KEY NOT NULL CHECK (replica BETWEEN 0 AND 63),
    name TEXT NOT NULL,
    enrolled_at INTEGER NOT NULL -- Unix time
) STRICT;

INSERT INTO "sync_device_new" (replica, name, enrolled_at)
SELECT replica, name, enrolled_at FROM "sync_device";

DROP TABLE "sync_device";
ALTER TABLE "sync_device_new" RENAME TO "sync_device";
