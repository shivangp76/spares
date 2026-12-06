-- A host's accounts as of 2026-12-06: every table is STRICT and has no defaults, so every insert
-- says what it writes. It replaces every accounts migration before it (see the git history for
-- them).

-- A host's accounts (see `spares_server::host::accounts`). Collections never refer to these, so a
-- user's directory can move between hosts.
CREATE TABLE user (
    -- Names the user's directory, `users/<id>`
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL UNIQUE COLLATE NOCASE,
    email TEXT UNIQUE COLLATE NOCASE,
    -- Argon2id, in the PHC string format, or NULL for an account that signs in without a password
    password_hash TEXT,
    admin INTEGER NOT NULL CHECK (admin IN (0, 1)),
    -- Unix times
    created_at INTEGER NOT NULL,
    email_verified_at INTEGER,
    disabled_at INTEGER
) STRICT;

-- Devices: the CLI, and other hosts whose copy of a collection syncs with this one
CREATE TABLE device_token (
    id INTEGER PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES user (id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    token_hash TEXT NOT NULL UNIQUE,
    -- Checked in Rust (`Scope`): `all`, `sync` for a host that only syncs, `read`, or scopes to come
    scope TEXT NOT NULL CHECK (length(scope) > 0),
    -- The replica of the collection the device enrolled as, which revoking the token frees
    replica INTEGER,
    created_at INTEGER NOT NULL,
    last_used_at INTEGER,
    revoked_at INTEGER
) STRICT;

CREATE INDEX device_token_user ON device_token (user_id);

-- Logins (see `spares_server::host::auth`). Secrets are stored as their blake3 hashes.

-- The web app's cookie sessions
CREATE TABLE session (
    token_hash TEXT PRIMARY KEY NOT NULL,
    user_id TEXT NOT NULL REFERENCES user (id) ON DELETE CASCADE,
    -- Sent back in `X-CSRF-Token` with every request that changes something
    csrf_token TEXT NOT NULL,
    user_agent TEXT,
    -- Unix times. Each use moves `expires_at` on.
    created_at INTEGER NOT NULL,
    last_used_at INTEGER NOT NULL,
    expires_at INTEGER NOT NULL
) STRICT;

CREATE INDEX session_user ON session (user_id);

-- What a user may use, where it differs from host.toml's [limits] (NULL: the host's), and what
-- they use (see `spares_server::host::limits`).
CREATE TABLE user_limits (
    user_id TEXT PRIMARY KEY NOT NULL REFERENCES user (id) ON DELETE CASCADE,
    sync_body_mb INTEGER,
    media_body_mb INTEGER,
    storage_mb INTEGER,
    requests_per_minute INTEGER,
    search_seconds INTEGER,
    renders_at_once INTEGER
) STRICT;

CREATE TABLE usage (
    user_id TEXT PRIMARY KEY NOT NULL REFERENCES user (id) ON DELETE CASCADE,
    -- The size of the user's directory when last measured, and when (Unix time)
    storage_bytes INTEGER NOT NULL,
    storage_measured_at INTEGER,
    -- Requests since the account was created
    requests INTEGER NOT NULL,
    last_request_at INTEGER
) STRICT;

-- Signups (see `spares_server::host::signup`)

-- Invites an admin made (`spares host invite`), for signups = "invite"
CREATE TABLE invite (
    code_hash TEXT PRIMARY KEY NOT NULL,
    created_at INTEGER NOT NULL,
    expires_at INTEGER NOT NULL,
    used_by TEXT REFERENCES user (id) ON DELETE SET NULL,
    used_at INTEGER
) STRICT;

-- Links sent by email: to verify an address, or to reset a password
CREATE TABLE email_token (
    token_hash TEXT PRIMARY KEY NOT NULL,
    user_id TEXT NOT NULL REFERENCES user (id) ON DELETE CASCADE,
    -- Checked in Rust: `verify`, `reset`, or purposes to come
    purpose TEXT NOT NULL CHECK (length(purpose) > 0),
    expires_at INTEGER NOT NULL
) STRICT;

CREATE INDEX idx_session_expires_at ON session (expires_at);
CREATE INDEX idx_email_token_user_id ON email_token (user_id);
CREATE INDEX idx_email_token_expires_at ON email_token (expires_at);
CREATE INDEX idx_invite_used_by ON invite (used_by);
