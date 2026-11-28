-- Missing indexes on accounts foreign keys and expiration columns.
CREATE INDEX IF NOT EXISTS idx_session_expires_at ON session(expires_at);
CREATE INDEX IF NOT EXISTS idx_email_token_user_id ON email_token(user_id);
CREATE INDEX IF NOT EXISTS idx_email_token_expires_at ON email_token(expires_at);
CREATE INDEX IF NOT EXISTS idx_invite_used_by ON invite(used_by);
