# Architecture

SMS Bank is a layered core-banking engine. Each layer has one job, which keeps
the money-moving code small, testable, and easy to audit.

```
           ┌─────────────────────────────────────────────────────┐
           │                      HTTP surface                    │
           │  POST /sms/inbound  ·  POST /api/v1/*  ·  GET /healthz│
           └───────────────────────────┬─────────────────────────┘
                                       │
                          ┌────────────▼────────────┐
                          │      BankingService     │  ← the heart
                          │  parse · auth · limits  │
                          │  transfer · statement   │
                          └────────────┬────────────┘
                                       │
             ┌─────────────────────────┼─────────────────────────┐
             │                         │                         │
     ┌───────▼──────┐        ┌─────────▼────────┐      ┌─────────▼────────┐
     │   domain     │        │     security     │      │     gateway      │
     │ Money Phone  │        │  Argon2id PINs   │      │ Mock / Twilio /  │
     │ Command      │        │                  │      │ Africa's Talking │
     └──────────────┘        └──────────────────┘      └──────────────────┘
                                       │
                          ┌────────────▼────────────┐
                          │   SQLite via SQLx       │
                          │ accounts · transactions │
                          │ ledger_entries · audit  │
                          └─────────────────────────┘
```

## Layers

| Module | Responsibility |
|---|---|
| `domain` | Pure value types. `Money` stores integer **cents** (never floats). `Phone` normalises to E.164. `parse_command` turns an SMS into a `Command`. No I/O. |
| `security` | Argon2id PIN hashing and verification. Plaintext PINs are never stored. |
| `db` | Connection pool setup (WAL, foreign keys, busy timeout) and embedded migrations. |
| `gateway` | `SmsGateway` trait + `MockGateway` (default) and optional live adapters. |
| `service` | `BankingService`: registration, transfers, balance, statements, limits, lockout, idempotency, audit. |
| `handlers` | Axum routes: SMS webhook and REST API. Thin — they delegate to the service. |
| `cli` | `serve`, `init`, `seed`, `simulate`, `repl`. |

## The transfer path (the important part)

A transfer is **one database transaction**:

1. Look up sender; reject treasury accounts; enforce lockout.
2. Verify the PIN. On failure, increment `failed_pin_attempts` (and lock if needed) and commit that counter, then reject.
3. Look up recipient.
4. Enforce the daily outgoing limit (sum of today's completed transfers).
5. Reset failed attempts (correct PIN).
6. **Conditional debit:** `UPDATE accounts SET balance = balance - ? WHERE id = ? AND balance >= ?`. If zero rows are affected, funds are insufficient → rollback.
7. Credit the recipient.
8. Insert the `transactions` row (unique `reference_id`).
9. Insert **two** `ledger_entries`: one `debit` (sender) and one `credit` (recipient), each with `balance_after_cents`.
10. Append a hash-chained `audit_log` row.
11. Commit.

Because step 6 is a conditional update, two concurrent transfers can never
overdraw an account. Because everything is inside one transaction, a crash
mid-transfer leaves no partial state.

## Idempotency

`processed_messages(external_id PRIMARY KEY)` stores the reply for every inbound
message. If the gateway retries the same message id, the cached reply is
returned and nothing is re-executed. `transactions.reference_id` is also
`UNIQUE`, giving a second line of defence against double-charging.

## Double-entry ledger

Every movement creates a balanced pair of ledger entries. The sum of debits
equals the sum of credits for all transfers (verified by an integration test).
The only non-balanced entry is the one-time **treasury genesis** that issues the
initial money supply — analogous to a central bank issuing currency.

## Audit log hash chain

Each audit row stores `prev_hash` (the previous row's `entry_hash`) and
`entry_hash = SHA-256(prev_hash | event_type | detail | created_at)`. The first
row chains from 64 zeros. Altering or deleting any row breaks the chain, which
can be detected by recomputing it.

## Data model

```
accounts          id, phone UNIQUE, name, pin_hash, balance_cents,
                  account_type, kyc_status, failed_pin_attempts,
                  locked_until, created_at, updated_at
transactions      id, reference_id UNIQUE, from_account_id, to_account_id,
                  amount_cents, kind, status, created_at
ledger_entries    id, transaction_id, account_id, direction, amount_cents,
                  balance_after_cents, created_at
audit_log         id, event_type, actor_phone, detail, prev_hash, entry_hash,
                  created_at
processed_messages external_id PRIMARY KEY, response, created_at
```

## Why SQLite now, PostgreSQL later

SQLite keeps the project zero-setup: clone, `cargo run`, done. All SQL lives
behind `BankingService`, and the schema is portable. Moving to PostgreSQL for
production means swapping the pool type, translating the migration dialect, and
enabling the `postgres` SQLx feature — tracked in `ROADMAP.md`.
