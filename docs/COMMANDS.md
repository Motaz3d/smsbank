# SMS Commands

Every command is a single SMS. The first word is the verb (case-insensitive).
The PIN is always the last token and is never echoed back.

## `JOIN <name> <pin>`

Register a new account for the sending phone number.

```
JOIN Motaz 1234
→ Account created for Motaz (+250700000001). Balance: 0.00.
```

- `<name>` may contain spaces; the final token is the PIN.
- PIN must be 4–6 digits.

## `TRF <amount> <phone> <pin>`

Transfer `amount` (major units) to `phone`.

```
TRF 2500 +250700000002 1234
→ Sent 2500.00 to +250700000002. New balance: 2500.00. Ref: 3f2c...
```

- `amount` accepts `2500` or `2500.50`.
- `phone` accepts international (`+250700000002`) or local (`0700000002`).
- Possible errors: `Insufficient funds.`, `Invalid PIN.`, `Amount exceeds the per-transaction limit.`, `Amount exceeds the daily limit.`, `Cannot transfer to the same account.`

## `BAL <pin>`

```
BAL 1234
→ Your balance is 2500.00 (+250700000001).
```

## `STMT <pin>`

Show the most recent transactions (default 5).

```
STMT 1234
→ Last 2 transactions for +250700000001:
  -2500.00 +250700000002 2026-12-20 12:34
  +5000.00 +000000000000 2026-12-20 12:30
```

A leading `-` is money out (debit); `+` is money in (credit).

## `PIN <old> <new>`

Change the PIN.

```
PIN 1234 5678
→ PIN changed successfully.
```

## `HELP`

```
HELP
→ SMS Bank commands:
  JOIN <name> <pin> - register
  TRF <amount> <phone> <pin> - transfer
  BAL <pin> - balance
  STMT <pin> - statement
  PIN <old> <new> - change PIN
  HELP - this help
```

## Security behaviour

- After `MAX_PIN_ATTEMPTS` (default 3) wrong PINs the account is locked for
  `LOCK_DURATION_SECS` (default 900s). A correct PIN clears the counter.
- Re-sending the same message (same gateway message id) returns the cached
  reply and never charges twice.
