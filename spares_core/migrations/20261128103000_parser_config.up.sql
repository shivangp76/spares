-- Extensible JSON configuration per parser row (default `{}` for built-in parsers),
-- enabling config-driven custom parser variants (e.g. `{"base": "latex-note"}`) that sync
-- across replicas without recompiling spares.

ALTER TABLE parser ADD COLUMN config TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(config));

DROP TRIGGER IF EXISTS sync_parser_update;
CREATE TRIGGER sync_parser_update AFTER UPDATE ON parser
WHEN NEW.usn = OLD.usn AND OLD.usn != -1 AND NOT EXISTS (SELECT 1 FROM sync_applying)
    AND (OLD.name IS NOT NEW.name OR OLD.config IS NOT NEW.config)
BEGIN
    INSERT OR IGNORE INTO sync_base (kind, oid, snapshot)
    VALUES ('parser', OLD.id, json_object('id', OLD.id, 'name', OLD.name, 'config', json(OLD.config)));
    UPDATE parser SET usn = -1 WHERE id = NEW.id;
END;

DROP TRIGGER IF EXISTS sync_parser_before_delete;
CREATE TRIGGER sync_parser_before_delete BEFORE DELETE ON parser
WHEN OLD.usn != -1 AND NOT EXISTS (SELECT 1 FROM sync_applying)
BEGIN
    INSERT OR IGNORE INTO sync_base (kind, oid, snapshot)
    VALUES ('parser', OLD.id, json_object('id', OLD.id, 'name', OLD.name, 'config', json(OLD.config)));
END;
