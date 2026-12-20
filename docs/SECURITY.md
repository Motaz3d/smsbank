# Security

This document explains the controls implemented in the code, the threats they
address, and what still needs to be done before handling real money.

## Controls implemented

| Control | Where | What it stops |
|---|---|---|
| **PIN hashing (Argon2id)** | `security/pin.rs` | Database leaks revealing PINs. Plaintext is never stored or logged. |
| **PIN format check** | `security/pin.rs` | Weak PINs (must be 4–6 digits). |
| **PIN lockout** | `service/banking.rs` | Online PIN brute force (default: 3 attempts → locked 900s). |
| **Per-transaction limit** | `service/banking.rs` | Oversized single transfers (`MAX_TRANSFER`). |
| **Daily limit (global + per-account)** | `service/banking.rs` | Draining an account over many small transfers (`DAILY_LIMIT`, or an account override). |
| **OTP confirmation for large transfers** | `service/banking.rs` | Unauthorized or accidental large transfers (code sent separately, expires, attempts limited). |
| **Rate limiting per phone** | `service/banking.rs` | SMS flooding / abuse (`RATE_LIMIT_MAX` per window). |
| **Idempotency** | `processed_messages` + unique `reference_id` | Double-charging from gateway retries. |
| **Atomic transfers** | single DB transaction | Partial/corrupted state on crash. |
| **Conditional debit** | `WHERE balance >= amount` | Race-condition overdrafts. |
| **Double-entry ledger** | `ledger_entries` | Silent money creation; enables reconciliation. |
| **Hash-chained audit** | `audit_log` | Undetected tampering with the trail. |
| **Secrets from env** | `config.rs` / `.env.example` | Credentials committed to git. |
| **Treasury login blocked** | `service/banking.rs` | Logging into the internal treasury account. |

## How the OTP flow works

1. `TRF` with `amount >= OTP_THRESHOLD` verifies the PIN and limits first.
2. A pending transfer is stored with a **hashed** 6-digit OTP and an expiry.
3. The OTP is delivered to the sender's phone through the configured gateway.
4. `CONFIRM <code>` checks the hash, the expiry and the attempt counter, then
   executes the transfer atomically (re-checking the daily limit and balance).
5. A newer `TRF` supersedes any earlier pending transfer.

The plaintext OTP is never stored and never included in the sender's reply.

## Threat model notes

- **SMS is not encrypted.** Messages travel in cleartext through carriers. This
  is why the PIN is only one factor and why OTP, limits, lockout and audit matter.
  For real money, prefer OTP via a separate channel (app / hardware token).
- **Sender spoofing.** SMS sender IDs can be spoofed in some networks. A real
  deployment should verify the MSISDN at the gateway and treat inbound SMS as
  untrusted input (the parser already does).
- **Insider access.** The hash-chained audit log and double-entry ledger make
  tampering detectable, but the database itself should be access-controlled and
  backed up.

## Production hardening checklist (before real money)

- [ ] Run behind TLS (reverse proxy or `rustls`) and terminate TLS only at trusted hops.
- [ ] Replace SQLite with PostgreSQL and enable replication + point-in-time recovery.
- [ ] Store signing keys / secrets in an HSM or secret manager, not `.env`.
- [ ] Deliver OTP through an independent channel (app, hardware token, voice).
- [ ] Add per-phone rate limiting at the edge as well as in-app.
- [ ] Implement KYC/AML checks and sanctions screening before activating accounts.
- [ ] Enable tamper-evident log shipping to an append-only store.
- [ ] Schedule an independent security audit and penetration test.
- [ ] Define incident response and key-rotation procedures.
- [ ] Complete the licensing/regulatory process for your jurisdiction.

## Regulatory disclaimer

Running real money for the public requires a licensed entity (bank, e-money
institution, or payment institution), KYC/AML compliance, and an external
security audit. **Licensing and compliance are the operator's responsibility,
not the code's.** This project is a strong, production-oriented technical
foundation — not a license to operate.

## Reporting a vulnerability

Please open a private security advisory on GitHub rather than a public issue.
