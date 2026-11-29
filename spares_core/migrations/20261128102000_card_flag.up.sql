-- Card-level colored flags (0 = none, 1 = red, 2 = orange, 3 = green, 4 = blue, 5 = pink,
-- 6 = turquoise, 7 = purple), matching Anki's 7 card flags.

ALTER TABLE card ADD COLUMN flag INTEGER NOT NULL DEFAULT 0 CHECK (flag BETWEEN 0 AND 7);

CREATE INDEX IF NOT EXISTS idx_card_flag ON card(flag) WHERE flag != 0;

DROP VIEW IF EXISTS sync_card_snapshot;
CREATE VIEW sync_card_snapshot AS
SELECT c.id AS id, json_object(
    'id', c.id,
    'note_id', c.note_id,
    'order', c."order",
    'back_type', c.back_type,
    'created_at', c.created_at,
    'updated_at', c.updated_at,
    'due', c.due,
    'stability', c.stability,
    'stability_fast', c.stability_fast,
    'difficulty', c.difficulty,
    'desired_retention', c.desired_retention,
    'special_state', c.special_state,
    'state', c.state,
    'flag', c.flag,
    'custom_data', json(c.custom_data),
    'tags', (SELECT json_group_array(tag_id) FROM
        (SELECT tag_id FROM card_tag WHERE card_id = c.id ORDER BY tag_id))
) AS snapshot
FROM card c;

DROP TRIGGER IF EXISTS sync_card_update;
CREATE TRIGGER sync_card_update AFTER UPDATE ON card
WHEN NEW.usn = OLD.usn AND OLD.usn != -1 AND NOT EXISTS (SELECT 1 FROM sync_applying)
    AND (OLD.note_id IS NOT NEW.note_id OR OLD."order" IS NOT NEW."order"
        OR OLD.back_type IS NOT NEW.back_type OR OLD.due IS NOT NEW.due
        OR OLD.stability IS NOT NEW.stability OR OLD.stability_fast IS NOT NEW.stability_fast
        OR OLD.difficulty IS NOT NEW.difficulty
        OR OLD.desired_retention IS NOT NEW.desired_retention
        OR OLD.special_state IS NOT NEW.special_state OR OLD.state IS NOT NEW.state
        OR OLD.flag IS NOT NEW.flag
        OR OLD.custom_data IS NOT NEW.custom_data OR OLD.created_at IS NOT NEW.created_at)
BEGIN
    INSERT OR IGNORE INTO sync_base (kind, oid, snapshot)
    VALUES ('card', OLD.id, json_object(
        'id', OLD.id,
        'note_id', OLD.note_id,
        'order', OLD."order",
        'back_type', OLD.back_type,
        'created_at', OLD.created_at,
        'updated_at', OLD.updated_at,
        'due', OLD.due,
        'stability', OLD.stability,
        'stability_fast', OLD.stability_fast,
        'difficulty', OLD.difficulty,
        'desired_retention', OLD.desired_retention,
        'special_state', OLD.special_state,
        'state', OLD.state,
        'flag', OLD.flag,
        'custom_data', json(OLD.custom_data),
        'tags', (SELECT json_group_array(tag_id) FROM
            (SELECT tag_id FROM card_tag WHERE card_id = OLD.id ORDER BY tag_id))
    ));
    UPDATE card SET usn = -1 WHERE id = NEW.id;
END;
