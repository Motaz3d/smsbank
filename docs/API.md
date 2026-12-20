# HTTP API

Base URL: `http://localhost:8080`

All request and response bodies are JSON. Errors use `{ "error": "..." }` with
an appropriate HTTP status code.

## Health

### `GET /healthz`

```json
{ "status": "ok" }
```

## SMS webhook

### `POST /sms/inbound`

Process one inbound SMS and return the reply. Used by the `mock` gateway; live
gateways map their payload to this shape.

Request:

```json
{ "from": "+250700000001", "text": "BAL 1234", "external_id": "demo-1" }
```

Response:

```json
{ "reply": "Your balance is 2500.00 (+250700000001)." }
```

`external_id` is the idempotency key. Sending the same `external_id` twice
returns the cached reply without re-executing the command. Inbound messages are
also rate-limited per phone.

## Accounts

### `POST /api/v1/accounts`

Create an account.

```json
{ "phone": "+250700000003", "name": "Carol", "pin": "1234" }
```

`201 Created`:

```json
{
  "phone": "+250700000003",
  "name": "Carol",
  "balance": "0.00",
  "balance_cents": 0,
  "account_type": "individual",
  "kyc_status": "pending",
  "daily_limit_cents": null
}
```

### `POST /api/v1/accounts/balance`

Authenticated balance lookup.

```json
{ "phone": "+250700000001", "pin": "1234" }
```

`200 OK` → `AccountView` (as above).

### `POST /api/v1/accounts/statement`

Authenticated statement lookup.

```json
{ "phone": "+250700000001", "pin": "1234", "limit": 10 }
```

`200 OK`:

```json
[
  {
    "reference_id": "3f2c...",
    "direction": "debit",
    "amount": "2500.00",
    "amount_cents": 250000,
    "counterparty": "+250700000002",
    "status": "completed",
    "created_at": "2026-12-20T12:34:56.789+00:00"
  }
]
```

### `POST /api/v1/accounts/daily-limit`

Admin: set or clear a per-account daily outgoing limit. Omit `limit` (or send
`null`) to fall back to the global default.

```json
{ "phone": "+250700000001", "limit": "1000" }
```

`200 OK` → updated `AccountView`.

## Transfers

### `POST /api/v1/transfers`

```json
{
  "from": "+250700000001",
  "to": "+250700000002",
  "amount": "2500",
  "pin": "1234",
  "external_id": "optional-idempotency-key"
}
```

`200 OK` (small transfer):

```json
{
  "reference_id": "3f2c...",
  "amount_cents": 250000,
  "from_balance_cents": 250000,
  "to": "+250700000002"
}
```

`202 Accepted` (large transfer — OTP required):

```json
{
  "status": "otp_required",
  "message": "Confirmation required. An OTP was sent to the sender's phone; confirm it to complete the transfer."
}
```

### `POST /api/v1/transfers/confirm`

Confirm a pending large transfer with the OTP that was sent to the sender.

```json
{ "phone": "+250700000001", "otp": "123456" }
```

`200 OK` → same shape as a completed transfer.

## Status codes

| Code | Meaning |
|---|---|
| `200` | Success |
| `201` | Account created |
| `202` | OTP required to confirm the transfer |
| `400` | Bad input / invalid PIN / invalid or expired OTP / limits / self-transfer |
| `404` | Account not found |
| `409` | Account already exists / duplicate reference |
| `423` | Account locked |
| `429` | Rate limited (too many messages) |
| `428` | Precondition required (OTP confirmation needed) |
| `500` | Internal error |

## Demo with curl

```bash
# seed first: cargo run -- seed

curl -s -X POST localhost:8080/sms/inbound \
  -H 'content-type: application/json' \
  -d '{"from":"+250700000001","text":"TRF 2500 +250700000002 1234","external_id":"c1"}'

curl -s -X POST localhost:8080/api/v1/accounts/balance \
  -H 'content-type: application/json' \
  -d '{"phone":"+250700000002","pin":"1234"}'
```
