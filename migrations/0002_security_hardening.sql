-- 0002_security_hardening.sql
-- Adds: per-account daily limits, OTP confirmation for large transfers,
-- and per-phone rate limiting.

-- Optional per-account daily outgoing limit (NULL = use the global default).
ALTER TABLE accounts ADD COLUMN daily_limit_cents INTEGER;

-- Pending transfers awaiting OTP confirmation.
CREATE TABLE IF NOT EXISTS pending_transfers (
    id           INTEGER PRIMARY KEY AUTOINCREMENT,
    account_id   INTEGER NOT NULL REFERENCES accounts(id),
    to_phone     TEXT    NOT NULL,
    amount_cents INTEGER NOT NULL CHECK (amount_cents > 0),
    otp_hash     TEXT    NOT NULL,
    attempts     INTEGER NOT NULL DEFAULT 0,
    expires_at   TEXT    NOT NULL,
    status       TEXT    NOT NULL DEFAULT 'pending',
    created_at   TEXT    NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_pending_account ON pending_transfers(account_id, status);

-- Sliding-window rate limiting events per phone.
CREATE TABLE IF NOT EXISTS rate_limit_events (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    phone      TEXT    NOT NULL,
    created_at TEXT    NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_rate_phone ON rate_limit_events(phone, created_at);
