-- no-transaction
-- Allow passwordless accounts (for future passkeys / OIDC) and extensible token scopes
-- without needing a table rebuild after 1.0.

PRAGMA foreign_keys = OFF;

BEGIN TRANSACTION;

CREATE TABLE user_new (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL UNIQUE COLLATE NOCASE,
    email TEXT UNIQUE COLLATE NOCASE,
    -- Argon2id PHC string, or NULL for accounts that sign in without a password
    password_hash TEXT,
    admin INTEGER NOT NULL CHECK (admin IN (0, 1)),
    created_at INTEGER NOT NULL,
    email_verified_at INTEGER,
    disabled_at INTEGER
) STRICT;

INSERT INTO user_new (id, name, email, password_hash, admin, created_at, email_verified_at, disabled_at)
SELECT id, name, email, password_hash, admin, created_at, email_verified_at, disabled_at FROM user;

DROP TABLE user;
ALTER TABLE user_new RENAME TO user;

CREATE TABLE device_token_new (
    id INTEGER PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES user (id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    token_hash TEXT NOT NULL UNIQUE,
    -- Validated in Rust (`Scope`), e.g. `all`, `sync`, `read`, or future scopes
    scope TEXT NOT NULL CHECK (length(scope) > 0),
    replica INTEGER,
    created_at INTEGER NOT NULL,
    last_used_at INTEGER,
    revoked_at INTEGER
) STRICT;

INSERT INTO device_token_new (id, user_id, name, token_hash, scope, replica, created_at, last_used_at, revoked_at)
SELECT id, user_id, name, token_hash, scope, replica, created_at, last_used_at, revoked_at FROM device_token;

DROP TABLE device_token;
ALTER TABLE device_token_new RENAME TO device_token;

CREATE INDEX IF NOT EXISTS device_token_user ON device_token (user_id);

COMMIT;

PRAGMA foreign_keys = ON;
PRAGMA foreign_key_check;
