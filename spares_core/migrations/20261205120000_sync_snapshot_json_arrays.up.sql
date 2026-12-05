-- The JSON arrays in the sync snapshots (a note's or a card's `tags`, a note's `keywords`) come from
-- a scalar subquery, whose result SQLite 3.54.1 no longer marks as JSON, so `json_object` stored
-- each as a string ("[]" instead of []) and the snapshots no longer parsed. `json(...)` around the
-- subquery marks it as JSON again, on every SQLite version.

DROP VIEW IF EXISTS sync_note_snapshot;
CREATE VIEW sync_note_snapshot AS
SELECT n.id AS id, json_object(
    'id', n.id,
    'data', n.data,
    'created_at', n.created_at,
    'updated_at', n.updated_at,
    'custom_data', json(n.custom_data),
    'parser_id', n.parser_id,
    'tags', json((SELECT json_group_array(tag_id) FROM
        (SELECT tag_id FROM note_tag WHERE note_id = n.id ORDER BY tag_id))),
    'keywords', json((SELECT json_group_array(keyword) FROM
        (SELECT keyword FROM note_keyword WHERE note_id = n.id AND embedded = 0 ORDER BY keyword)))
) AS snapshot
FROM note n;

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
    'tags', json((SELECT json_group_array(tag_id) FROM
        (SELECT tag_id FROM card_tag WHERE card_id = c.id ORDER BY tag_id)))
) AS snapshot
FROM card c;

DROP TRIGGER IF EXISTS sync_note_update;
CREATE TRIGGER sync_note_update AFTER UPDATE ON note
WHEN NEW.usn = OLD.usn AND OLD.usn != -1 AND NOT EXISTS (SELECT 1 FROM sync_applying)
    AND (OLD.data IS NOT NEW.data OR OLD.custom_data IS NOT NEW.custom_data
        OR OLD.parser_id IS NOT NEW.parser_id OR OLD.created_at IS NOT NEW.created_at)
BEGIN
    INSERT OR IGNORE INTO sync_base (kind, oid, snapshot)
    VALUES ('note', OLD.id, json_object(
        'id', OLD.id,
        'data', OLD.data,
        'created_at', OLD.created_at,
        'updated_at', OLD.updated_at,
        'custom_data', json(OLD.custom_data),
        'parser_id', OLD.parser_id,
        'tags', json((SELECT json_group_array(tag_id) FROM
            (SELECT tag_id FROM note_tag WHERE note_id = OLD.id ORDER BY tag_id))),
        'keywords', json((SELECT json_group_array(keyword) FROM
            (SELECT keyword FROM note_keyword
             WHERE note_id = OLD.id AND embedded = 0 ORDER BY keyword)))
    ));
    UPDATE note SET usn = -1 WHERE id = NEW.id;
END;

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
        'tags', json((SELECT json_group_array(tag_id) FROM
            (SELECT tag_id FROM card_tag WHERE card_id = OLD.id ORDER BY tag_id)))
    ));
    UPDATE card SET usn = -1 WHERE id = NEW.id;
END;
