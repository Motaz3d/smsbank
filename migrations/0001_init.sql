-- 0001_init.sql
-- Core schema for the SMS Bank engine (SQLite dialect).
-- Amounts are stored in minor units (cents) as INTEGER to avoid float rounding.

CREATE TABLE IF NOT EXISTS accounts (
    id                  INTEGER PRIMARY KEY AUTOINCREMENT,
    phone               TEXT    NOT NULL UNIQUE,
    name                TEXT    NOT NULL,
    pin_hash            TEXT    NOT NULL,
    balance_cents       INTEGER NOT NULL DEFAULT 0 CHECK (balance_cents >= 0),
    account_type        TEXT    NOT NULL DEFAULT 'individual',
    kyc_status          TEXT    NOT NULL DEFAULT 'pending',
    failed_pin_attempts INTEGER NOT NULL DEFAULT 0,
    locked_until        TEXT,
    created_at          TEXT    NOT NULL,
    updated_at          TEXT    NOT NULL
);

CREATE TABLE IF NOT EXISTS transactions (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    reference_id    TEXT    NOT NULL UNIQUE,
    from_account_id INTEGER NOT NULL REFERENCES accounts(id),
    to_account_id   INTEGER NOT NULL REFERENCES accounts(id),
    amount_cents    INTEGER NOT NULL CHECK (amount_cents > 0),
    kind            TEXT    NOT NULL DEFAULT 'transfer',
    status          TEXT    NOT NULL DEFAULT 'completed',
    created_at      TEXT    NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_transactions_from    ON transactions(from_account_id);
CREATE INDEX IF NOT EXISTS idx_transactions_to      ON transactions(to_account_id);
CREATE INDEX IF NOT EXISTS idx_transactions_created ON transactions(created_at);

-- Double-entry ledger: every movement produces one debit and one credit row.
CREATE TABLE IF NOT EXISTS ledger_entries (
    id                  INTEGER PRIMARY KEY AUTOINCREMENT,
    transaction_id      INTEGER NOT NULL REFERENCES transactions(id),
    account_id          INTEGER NOT NULL REFERENCES accounts(id),
    direction           TEXT    NOT NULL CHECK (direction IN ('debit', 'credit')),
    amount_cents        INTEGER NOT NULL CHECK (amount_cents > 0),
    balance_after_cents INTEGER NOT NULL,
    created_at          TEXT    NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_ledger_account ON ledger_entries(account_id);
CREATE INDEX IF NOT EXISTS idx_ledger_txn     ON ledger_entries(transaction_id);

-- Append-only audit trail. Each row is chained to the previous via prev_hash.
CREATE TABLE IF NOT EXISTS audit_log (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    event_type  TEXT    NOT NULL,
    actor_phone TEXT,
    detail      TEXT    NOT NULL,
    prev_hash   TEXT    NOT NULL,
    entry_hash  TEXT    NOT NULL,
    created_at  TEXT    NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_audit_created ON audit_log(created_at);

-- Idempotency: a gateway message id is processed at most once.
CREATE TABLE IF NOT EXISTS processed_messages (
    external_id TEXT PRIMARY KEY,
    response    TEXT NOT NULL,
    created_at  TEXT NOT NULL
);
