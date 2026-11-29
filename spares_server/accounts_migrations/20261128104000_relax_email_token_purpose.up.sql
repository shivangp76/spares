-- no-transaction
-- Relax `email_token.purpose` so future email token types (e.g. magic link, email change,
-- 2FA recovery) do not require rebuilding `email_token` after 1.0.

PRAGMA foreign_keys = OFF;

BEGIN TRANSACTION;

CREATE TABLE email_token_new (
    token_hash TEXT PRIMARY KEY NOT NULL,
    user_id TEXT NOT NULL REFERENCES user (id) ON DELETE CASCADE,
    -- Validated in Rust, e.g. `verify`, `reset`, or future token purposes
    purpose TEXT NOT NULL CHECK (length(purpose) > 0),
    expires_at INTEGER NOT NULL
) STRICT;

INSERT INTO email_token_new (token_hash, user_id, purpose, expires_at)
SELECT token_hash, user_id, purpose, expires_at FROM email_token;

DROP TABLE email_token;
ALTER TABLE email_token_new RENAME TO email_token;

CREATE INDEX IF NOT EXISTS idx_email_token_user_id ON email_token (user_id);
CREATE INDEX IF NOT EXISTS idx_email_token_expires_at ON email_token (expires_at);

COMMIT;

PRAGMA foreign_keys = ON;
PRAGMA foreign_key_check;
