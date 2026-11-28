-- Indexes missing from the pre-1.0 baseline, and dropping indexes already covered by unique ones.

-- card_tag lookups by tag_id (tag deletes, filtered tags, sync)
CREATE INDEX IF NOT EXISTS idx_card_tag_tag_id ON card_tag(tag_id);

-- grave queries filter by usn (< 0, > since, = -2) on every sync/dirty check
CREATE INDEX IF NOT EXISTS idx_grave_usn ON grave(usn);

-- Fast lookups by tag name (non-unique because two-way sync temporarily inserts remote
-- same-named tags before merging them)
CREATE INDEX IF NOT EXISTS idx_tag_name ON tag(name);

-- Redundant with composite unique/covering indexes on the same leading columns
DROP INDEX IF EXISTS idx_note_tag_note_id;
DROP INDEX IF EXISTS idx_card_tag_card_id;
DROP INDEX IF EXISTS idx_note_keyword_note_id;
