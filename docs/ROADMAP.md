# Roadmap

## Phase 1 — Core engine (delivered)

- [x] Accounts, Argon2id PINs, balance, statement, PIN change
- [x] Atomic transfers with double-entry ledger
- [x] Idempotent inbound SMS handling
- [x] Per-transaction and daily limits, PIN lockout
- [x] OTP confirmation for large transfers
- [x] Per-phone rate limiting
- [x] Per-account daily limit override
- [x] Hash-chained audit log
- [x] Mock SMS gateway + CLI simulator (zero setup)
- [x] REST API + SMS webhook
- [x] Unit + integration tests
- [x] Docker, CI, bilingual docs, editorial landing page

## Phase 2 — Business & production

- [ ] Business accounts, roles and permissions (admin / operator / viewer)
- [ ] Bulk / batch payments and scheduled transfers
- [ ] PostgreSQL backend with replication and point-in-time recovery
- [ ] KYC/AML workflow and account activation states
- [ ] OTP delivery via an independent channel (app / hardware token / voice)
- [ ] Metrics (Prometheus) and structured audit shipping
- [ ] Backup, restore and disaster-recovery runbooks

## Phase 3 — Institutional

- [ ] HSM integration for signing keys
- [ ] USSD gateway adapter
- [ ] Interbank settlement and regulatory reporting
- [ ] High availability and disaster recovery
- [ ] Independent security audit and penetration test

## Nice to have

- [ ] `sqlx` compile-time checked queries (offline cache)
- [ ] OpenAPI spec for the REST API
- [ ] Web dashboard for operators
- [ ] Localisation of SMS replies (Arabic / French / Kinyarwanda)
