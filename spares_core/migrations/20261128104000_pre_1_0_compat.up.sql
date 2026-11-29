-- no-transaction
-- Pre-1.0 compatibility polish:
-- 1. Update `sync_received` triggers so synced `card.flag` and `parser.config` edits are recorded
--    and cannot be silently clobbered by a subsequent local undo.
-- 2. Relax rigid `CHECK` constraints on `grave`, `sync_base`, `note_link`, and `review_log` so
--    additive `1.x` features (new synced entities, link relations, or review log kinds) do not
--    require table rebuilds.

PRAGMA foreign_keys = OFF;
PRAGMA legacy_alter_table = ON;

BEGIN TRANSACTION;

DROP TRIGGER IF EXISTS sync_received_parser_update;
CREATE TRIGGER sync_received_parser_update AFTER UPDATE ON parser
WHEN EXISTS (SELECT 1 FROM sync_applying)
    AND (OLD.name IS NOT NEW.name OR OLD.config IS NOT NEW.config)
BEGIN
    INSERT INTO sync_received (kind, oid, event_id)
    VALUES ('parser', NEW.id, (SELECT COALESCE(MAX(id), 0) FROM event))
    ON CONFLICT (kind, oid) DO UPDATE SET event_id = excluded.event_id;
END;

DROP TRIGGER IF EXISTS sync_received_card_update;
CREATE TRIGGER sync_received_card_update AFTER UPDATE ON card
WHEN EXISTS (SELECT 1 FROM sync_applying)
    AND (OLD.note_id IS NOT NEW.note_id OR OLD."order" IS NOT NEW."order"
        OR OLD.back_type IS NOT NEW.back_type OR OLD.due IS NOT NEW.due
        OR OLD.stability IS NOT NEW.stability OR OLD.stability_fast IS NOT NEW.stability_fast
        OR OLD.difficulty IS NOT NEW.difficulty
        OR OLD.desired_retention IS NOT NEW.desired_retention
        OR OLD.special_state IS NOT NEW.special_state OR OLD.state IS NOT NEW.state
        OR OLD.flag IS NOT NEW.flag
        OR OLD.custom_data IS NOT NEW.custom_data OR OLD.created_at IS NOT NEW.created_at)
BEGIN
    INSERT INTO sync_received (kind, oid, event_id)
    VALUES ('card', NEW.id, (SELECT COALESCE(MAX(id), 0) FROM event))
    ON CONFLICT (kind, oid) DO UPDATE SET event_id = excluded.event_id;
    INSERT INTO sync_received (kind, oid, event_id)
    VALUES ('note', NEW.note_id, (SELECT COALESCE(MAX(id), 0) FROM event))
    ON CONFLICT (kind, oid) DO UPDATE SET event_id = excluded.event_id;
    INSERT INTO sync_received (kind, oid, event_id)
    VALUES ('note', OLD.note_id, (SELECT COALESCE(MAX(id), 0) FROM event))
    ON CONFLICT (kind, oid) DO UPDATE SET event_id = excluded.event_id;
END;

-- Relax `grave.kind` from a closed IN-list to non-empty text.
CREATE TABLE "grave_new" (
    oid INTEGER NOT NULL,
    kind TEXT NOT NULL CHECK (length(kind) > 0),
    usn INTEGER NOT NULL,
    PRIMARY KEY (oid, kind)
) STRICT;
INSERT INTO "grave_new" (oid, kind, usn) SELECT oid, kind, usn FROM "grave";
DROP TABLE "grave";
ALTER TABLE "grave_new" RENAME TO "grave";
CREATE INDEX IF NOT EXISTS idx_grave_usn ON grave(usn);

-- Relax `sync_base.kind` from a closed IN-list to non-empty text.
CREATE TABLE "sync_base_new" (
    kind TEXT NOT NULL CHECK (length(kind) > 0),
    oid INTEGER NOT NULL,
    snapshot TEXT NOT NULL CHECK (json_valid(snapshot)),
    PRIMARY KEY (kind, oid)
) STRICT;
INSERT INTO "sync_base_new" (kind, oid, snapshot) SELECT kind, oid, snapshot FROM "sync_base";
DROP TABLE "sync_base";
ALTER TABLE "sync_base_new" RENAME TO "sync_base";

-- Relax `note_link.relation` to allow future non-negative relation kinds (0=Prerequisite,
-- 1=Dependent, 2=Related, 3+=future).
CREATE TABLE "note_link_new" (
    id INTEGER PRIMARY KEY NOT NULL,
    parent_note_id INTEGER NOT NULL,
    linked_note_id INTEGER,
    "order" INTEGER NOT NULL,
    searched_keyword TEXT NOT NULL,
    matched_keyword TEXT,
    score REAL,
    -- Which way the link points (`LinkRelation`): 0 when the note with the link builds on the
    -- note it links to, 1 when the linked note builds on it, 2 when neither does.
    relation INTEGER NOT NULL CHECK (relation >= 0),
    FOREIGN KEY (parent_note_id) REFERENCES note(id) ON DELETE CASCADE,
    FOREIGN KEY (linked_note_id) REFERENCES note(id) ON DELETE SET NULL
) STRICT;
INSERT INTO "note_link_new" (id, parent_note_id, linked_note_id, "order", searched_keyword, matched_keyword, score, relation)
SELECT id, parent_note_id, linked_note_id, "order", searched_keyword, matched_keyword, score, relation FROM "note_link";
DROP TABLE "note_link";
ALTER TABLE "note_link_new" RENAME TO "note_link";
CREATE INDEX IF NOT EXISTS idx_note_link_parent_note_id ON note_link(parent_note_id);
CREATE INDEX IF NOT EXISTS idx_note_link_linked_note_id ON note_link(linked_note_id);

CREATE TRIGGER note_position_link_insert AFTER INSERT ON note_link
BEGIN
    UPDATE note_position_version SET token = randomblob(16);
END;

CREATE TRIGGER note_position_link_delete AFTER DELETE ON note_link
BEGIN
    UPDATE note_position_version SET token = randomblob(16);
END;

CREATE TRIGGER note_position_link_update AFTER UPDATE ON note_link
BEGIN
    UPDATE note_position_version SET token = randomblob(16);
END;

-- Relax `review_log` rating constraint so reserved future kinds in 0..=31 may optionally carry a
-- rating without rebuilding `review_log`, while preserving strictness for existing kinds 0, 1, 16.
CREATE TABLE "review_log_new" (
    id INTEGER PRIMARY KEY NOT NULL,
    card_id INTEGER,
    reviewed_at INTEGER NOT NULL, -- Store as Unix Time
    -- Enum. 0 = Review, 1 = Forget, 16 = Cram. See `ReviewLogKind` in `model.rs`.
    -- 0..=15 are replayed into a card's memory state, 16..=31 only recorded; the rest of each
    -- range is reserved for future kinds.
    kind INTEGER NOT NULL CHECK (kind BETWEEN 0 AND 31),
    rating INTEGER,
    scheduler_name TEXT NOT NULL,
    scheduled_time INTEGER,
    recall_duration INTEGER,
    rate_duration INTEGER,
    previous_state INTEGER NOT NULL,
    tag_id INTEGER,
    custom_data TEXT NOT NULL CHECK (json_valid(custom_data)),
    usn INTEGER NOT NULL,
    previous_interval INTEGER,
    CHECK (kind NOT IN (0, 16) OR rating IS NOT NULL),
    CHECK (kind != 1 OR rating IS NULL),
    FOREIGN KEY (card_id) REFERENCES card(id) ON DELETE SET NULL,
    FOREIGN KEY (tag_id) REFERENCES tag(id) ON DELETE SET NULL
) STRICT;
INSERT INTO "review_log_new" (
    id, card_id, reviewed_at, kind, rating, scheduler_name, scheduled_time,
    recall_duration, rate_duration, previous_state, tag_id, custom_data, usn, previous_interval
)
SELECT
    id, card_id, reviewed_at, kind, rating, scheduler_name, scheduled_time,
    recall_duration, rate_duration, previous_state, tag_id, custom_data, usn, previous_interval
FROM "review_log";
DROP TABLE "review_log";
ALTER TABLE "review_log_new" RENAME TO "review_log";

CREATE INDEX IF NOT EXISTS idx_review_log_card_id_reviewed_at ON review_log(card_id, reviewed_at);
CREATE INDEX IF NOT EXISTS idx_review_log_reviewed_at ON review_log(reviewed_at);
CREATE INDEX IF NOT EXISTS idx_review_log_tag_id ON review_log(tag_id);
CREATE INDEX IF NOT EXISTS idx_review_log_usn ON review_log(usn);
CREATE INDEX IF NOT EXISTS idx_review_log_card_id_kind_reviewed_at ON review_log(
    card_id, kind, reviewed_at, id, previous_state, recall_duration, rate_duration
);

CREATE TRIGGER IF NOT EXISTS review_log_previous_interval_insert AFTER INSERT ON review_log
WHEN NEW.kind = 0 AND NEW.card_id IS NOT NULL
BEGIN
    UPDATE review_log SET previous_interval = (
        SELECT p.scheduled_time FROM review_log p
        WHERE p.card_id = review_log.card_id AND p.kind = 0
          AND p.reviewed_at <= review_log.reviewed_at
          AND (p.reviewed_at < review_log.reviewed_at OR p.id < review_log.id)
        ORDER BY p.reviewed_at DESC, p.id DESC LIMIT 1)
    WHERE id IN (NEW.id, (
        SELECT n.id FROM review_log n
        WHERE n.card_id = NEW.card_id AND n.kind = 0
          AND n.reviewed_at >= NEW.reviewed_at
          AND (n.reviewed_at > NEW.reviewed_at OR n.id > NEW.id)
        ORDER BY n.reviewed_at, n.id LIMIT 1));
END;

CREATE TRIGGER IF NOT EXISTS review_log_previous_interval_delete AFTER DELETE ON review_log
WHEN OLD.kind = 0 AND OLD.card_id IS NOT NULL
BEGIN
    UPDATE review_log SET previous_interval = OLD.previous_interval
    WHERE id = (
        SELECT n.id FROM review_log n
        WHERE n.card_id = OLD.card_id AND n.kind = 0
          AND n.reviewed_at >= OLD.reviewed_at
          AND (n.reviewed_at > OLD.reviewed_at OR n.id > OLD.id)
        ORDER BY n.reviewed_at, n.id LIMIT 1);
END;

CREATE TRIGGER IF NOT EXISTS review_log_previous_interval_update
AFTER UPDATE OF card_id, reviewed_at, kind, scheduled_time ON review_log
BEGIN
    UPDATE review_log SET previous_interval = CASE
        WHEN review_log.kind = 0 AND review_log.card_id IS NOT NULL THEN (
            SELECT p.scheduled_time FROM review_log p
            WHERE p.card_id = review_log.card_id AND p.kind = 0
              AND p.reviewed_at <= review_log.reviewed_at
              AND (p.reviewed_at < review_log.reviewed_at OR p.id < review_log.id)
            ORDER BY p.reviewed_at DESC, p.id DESC LIMIT 1)
        END
    WHERE id IN (NEW.id, (
        SELECT n.id FROM review_log n
        WHERE n.card_id = OLD.card_id AND n.kind = 0 AND n.id != NEW.id
          AND n.reviewed_at >= OLD.reviewed_at
          AND (n.reviewed_at > OLD.reviewed_at OR n.id > OLD.id)
        ORDER BY n.reviewed_at, n.id LIMIT 1), (
        SELECT n.id FROM review_log n
        WHERE n.card_id = NEW.card_id AND n.kind = 0 AND n.id != NEW.id
          AND n.reviewed_at >= NEW.reviewed_at
          AND (n.reviewed_at > NEW.reviewed_at OR n.id > NEW.id)
        ORDER BY n.reviewed_at, n.id LIMIT 1));
END;

CREATE TRIGGER IF NOT EXISTS sync_review_log_delete AFTER DELETE ON review_log
WHEN NOT EXISTS (SELECT 1 FROM sync_applying)
BEGIN
    INSERT OR REPLACE INTO grave (oid, kind, usn) VALUES (OLD.id, 'review_log', -1);
END;

CREATE TRIGGER IF NOT EXISTS sync_review_log_insert AFTER INSERT ON review_log
WHEN NOT EXISTS (SELECT 1 FROM sync_applying)
BEGIN
    DELETE FROM grave WHERE kind = 'review_log' AND oid = NEW.id;
END;

CREATE TRIGGER IF NOT EXISTS study_day_insert AFTER INSERT ON review_log
WHEN NEW.card_id IS NOT NULL AND NEW.kind = 0 AND NEW.reviewed_at >= (SELECT since FROM study_day_cache)
BEGIN
    INSERT INTO study_day_dirty VALUES (NEW.card_id, NEW.reviewed_at) ON CONFLICT DO NOTHING;
END;

CREATE TRIGGER IF NOT EXISTS study_day_delete AFTER DELETE ON review_log
WHEN OLD.card_id IS NOT NULL AND OLD.kind = 0 AND OLD.reviewed_at >= (SELECT since FROM study_day_cache)
BEGIN
    INSERT INTO study_day_dirty VALUES (OLD.card_id, OLD.reviewed_at) ON CONFLICT DO NOTHING;
END;

CREATE TRIGGER IF NOT EXISTS study_day_update
AFTER UPDATE OF card_id, reviewed_at, kind, previous_state, recall_duration, rate_duration, id ON review_log
BEGIN
    INSERT INTO study_day_dirty SELECT OLD.card_id, OLD.reviewed_at WHERE OLD.card_id IS NOT NULL AND OLD.kind = 0
        AND OLD.reviewed_at >= (SELECT since FROM study_day_cache) ON CONFLICT DO NOTHING;
    INSERT INTO study_day_dirty SELECT NEW.card_id, NEW.reviewed_at WHERE NEW.card_id IS NOT NULL AND NEW.kind = 0
        AND NEW.reviewed_at >= (SELECT since FROM study_day_cache) ON CONFLICT DO NOTHING;
END;

COMMIT;

PRAGMA legacy_alter_table = OFF;
PRAGMA foreign_keys = ON;
PRAGMA foreign_key_check;
