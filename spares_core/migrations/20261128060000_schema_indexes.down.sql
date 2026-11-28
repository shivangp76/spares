CREATE INDEX IF NOT EXISTS idx_note_tag_note_id ON note_tag(note_id);
CREATE INDEX IF NOT EXISTS idx_card_tag_card_id ON card_tag(card_id);
CREATE INDEX IF NOT EXISTS idx_note_keyword_note_id ON note_keyword(note_id);
DROP INDEX IF EXISTS idx_tag_name;
DROP INDEX IF EXISTS idx_grave_usn;
DROP INDEX IF EXISTS idx_card_tag_tag_id;
