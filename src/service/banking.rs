//! The core banking service.
//!
//! Everything that moves money lives here. Transfers run inside a single
//! database transaction so a transfer is all-or-nothing. Every movement is
//! recorded twice (debit + credit) in a double-entry ledger, and every
//! security-relevant event is appended to a hash-chained audit log.
//!
//! Security hardening:
//! - large transfers require an OTP confirmation (`CONFIRM <otp>`),
//! - inbound SMS are rate-limited per phone,
//! - each account can override the global daily limit.

use std::sync::Arc;

use serde::Serialize;
use sqlx::{FromRow, SqlitePool};
use thiserror::Error;

use crate::config::Config;
use crate::domain::{format_cents, parse_command, Command, Money, Phone};
use crate::gateway::SmsGateway;
use crate::security;

/// Phone number reserved for the internal treasury account.
pub const TREASURY_PHONE: &str = "+000000000000";
/// Initial money supply issued to the treasury at genesis (in cents).
const TREASURY_INITIAL_CENTS: i64 = 100_000_000_000;

#[derive(Debug, Error)]
pub enum ServiceError {
    #[error("database error: {0}")]
    Database(#[from] sqlx::Error),
    #[error("account not found")]
    AccountNotFound,
    #[error("account already exists")]
    AccountAlreadyExists,
    #[error("insufficient funds")]
    InsufficientFunds,
    #[error("invalid PIN")]
    InvalidPin,
    #[error("account is locked")]
    AccountLocked,
    #[error("amount exceeds the per-transaction limit")]
    ExceedsTransferLimit,
    #[error("amount exceeds the daily limit")]
    ExceedsDailyLimit,
    #[error("cannot transfer to the same account")]
    SelfTransfer,
    #[error("invalid PIN format: {0}")]
    InvalidPinFormat(String),
    #[error("invalid name")]
    InvalidName,
    #[error("command error: {0}")]
    Command(String),
    #[error("security error: {0}")]
    Security(String),
    #[error("duplicate message reference")]
    DuplicateReference,
    #[error("confirmation required")]
    OtpRequired,
    #[error("no pending transfer")]
    OtpNotFound,
    #[error("OTP expired")]
    OtpExpired,
    #[error("invalid OTP")]
    InvalidOtp,
    #[error("too many messages")]
    RateLimited,
    #[error("internal error: {0}")]
    Internal(String),
}

#[derive(Debug, Clone, FromRow)]
struct AccountRow {
    id: i64,
    phone: String,
    name: String,
    pin_hash: String,
    balance_cents: i64,
    account_type: String,
    kyc_status: String,
    failed_pin_attempts: i64,
    locked_until: Option<String>,
    daily_limit_cents: Option<i64>,
}

#[derive(Debug, Clone, FromRow)]
struct StatementRow {
    reference_id: String,
    amount_cents: i64,
    status: String,
    created_at: String,
    from_account_id: i64,
    from_phone: String,
    to_phone: String,
}

#[derive(Debug, Clone, FromRow)]
struct PendingRow {
    id: i64,
    to_phone: String,
    amount_cents: i64,
    otp_hash: String,
    attempts: i64,
    expires_at: String,
}

/// Public view of an account (never exposes the PIN hash).
#[derive(Debug, Clone, Serialize)]
pub struct AccountView {
    pub phone: String,
    pub name: String,
    pub balance: String,
    pub balance_cents: i64,
    pub account_type: String,
    pub kyc_status: String,
    pub daily_limit_cents: Option<i64>,
}

/// Public view of a transaction line for statements.
#[derive(Debug, Clone, Serialize)]
pub struct TransactionView {
    pub reference_id: String,
    pub direction: String,
    pub amount: String,
    pub amount_cents: i64,
    pub counterparty: String,
    pub status: String,
    pub created_at: String,
}

/// Result of a completed transfer.
#[derive(Debug, Clone)]
pub struct TransferReceipt {
    pub reference_id: String,
    pub amount_cents: i64,
    pub from_balance_cents: i64,
    pub to_phone: String,
}

pub struct BankingService {
    pool: SqlitePool,
    config: Arc<Config>,
    gateway: Option<Arc<dyn SmsGateway>>,
}

impl BankingService {
    pub fn new(pool: SqlitePool, config: Arc<Config>) -> Self {
        Self {
            pool,
            config,
            gateway: None,
        }
    }

    /// Construct a service that can deliver OTP messages through `gateway`.
    pub fn with_gateway(
        pool: SqlitePool,
        config: Arc<Config>,
        gateway: Arc<dyn SmsGateway>,
    ) -> Self {
        Self {
            pool,
            config,
            gateway: Some(gateway),
        }
    }

    pub fn pool(&self) -> &SqlitePool {
        &self.pool
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    // ------------------------------------------------------------------
    // Accounts
    // ------------------------------------------------------------------

    /// Register a new account for `phone`.
    pub async fn register(
        &self,
        phone: &Phone,
        name: &str,
        pin: &str,
    ) -> Result<AccountView, ServiceError> {
        let name = name.trim();
        if name.is_empty() || name.len() > 100 {
            return Err(ServiceError::InvalidName);
        }
        security::validate_pin_format(pin)
            .map_err(|e| ServiceError::InvalidPinFormat(e.to_string()))?;

        let existing: Option<i64> = sqlx::query_scalar("SELECT id FROM accounts WHERE phone = ?")
            .bind(phone.as_str())
            .fetch_optional(&self.pool)
            .await?;
        if existing.is_some() {
            return Err(ServiceError::AccountAlreadyExists);
        }

        let pin_hash =
            security::hash_pin(pin).map_err(|e| ServiceError::Security(e.to_string()))?;
        let now = now_rfc3339();

        let res = sqlx::query(
            "INSERT INTO accounts
               (phone, name, pin_hash, balance_cents, account_type, kyc_status,
                failed_pin_attempts, created_at, updated_at)
             VALUES (?, ?, ?, 0, 'individual', 'pending', 0, ?, ?)",
        )
        .bind(phone.as_str())
        .bind(name)
        .bind(&pin_hash)
        .bind(&now)
        .bind(&now)
        .execute(&self.pool)
        .await;

        match res {
            Ok(_) => {}
            Err(sqlx::Error::Database(db_err)) if db_err.is_unique_violation() => {
                return Err(ServiceError::AccountAlreadyExists);
            }
            Err(e) => return Err(ServiceError::Database(e)),
        }

        self.audit(
            "account_registered",
            Some(phone.as_str()),
            &format!("name={name}"),
        )
        .await?;

        let acct = self.get_account_by_phone(phone).await?;
        Ok(to_account_view(&acct))
    }

    /// Look up an account's public view.
    pub async fn get_account(&self, phone: &Phone) -> Result<AccountView, ServiceError> {
        let acct = self.get_account_by_phone(phone).await?;
        Ok(to_account_view(&acct))
    }

    /// Authenticated balance lookup (public wrapper for the REST API).
    pub async fn balance(&self, phone: &Phone, pin: &str) -> Result<AccountView, ServiceError> {
        let acct = self.authenticate(phone, pin).await?;
        Ok(to_account_view(&acct))
    }

    /// Authenticated statement lookup (public wrapper for the REST API).
    pub async fn statement_view(
        &self,
        phone: &Phone,
        pin: &str,
        limit: Option<i64>,
    ) -> Result<Vec<TransactionView>, ServiceError> {
        let acct = self.authenticate(phone, pin).await?;
        let limit = limit.unwrap_or(self.config.statement_limit).clamp(1, 50);
        self.statement(acct.id, limit).await
    }

    /// Admin: set (or clear) a per-account daily outgoing limit.
    pub async fn set_daily_limit(
        &self,
        phone: &Phone,
        limit: Option<Money>,
    ) -> Result<AccountView, ServiceError> {
        let acct = self.get_account_by_phone(phone).await?;
        let limit_cents = limit.map(|m| m.cents());
        sqlx::query("UPDATE accounts SET daily_limit_cents = ?, updated_at = ? WHERE id = ?")
            .bind(limit_cents)
            .bind(now_rfc3339())
            .bind(acct.id)
            .execute(&self.pool)
            .await?;
        self.audit(
            "daily_limit_set",
            Some(phone.as_str()),
            &format!("daily_limit_cents={limit_cents:?}"),
        )
        .await?;
        let acct = self.get_account_by_phone(phone).await?;
        Ok(to_account_view(&acct))
    }

    /// Admin operation: credit an account from the treasury (used for seeding
    /// and by the REST API). `reference` must be unique.
    pub async fn deposit(
        &self,
        phone: &Phone,
        amount: Money,
        reference: &str,
    ) -> Result<AccountView, ServiceError> {
        let treasury = self.ensure_treasury().await?;
        let mut tx = self.pool.begin().await?;

        let user = sqlx::query_as::<_, AccountRow>("SELECT * FROM accounts WHERE phone = ?")
            .bind(phone.as_str())
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(ServiceError::AccountNotFound)?;

        let now = now_rfc3339();
        Self::apply_transfer(
            &mut tx,
            treasury.id,
            user.id,
            amount.cents(),
            reference,
            "deposit",
            &now,
        )
        .await?;
        Self::append_audit(
            &mut tx,
            "deposit",
            Some(phone.as_str()),
            &format!("ref={reference} amount_cents={}", amount.cents()),
        )
        .await?;

        tx.commit().await?;

        let acct = self.get_account_by_phone(phone).await?;
        Ok(to_account_view(&acct))
    }

    // ------------------------------------------------------------------
    // Inbound SMS entry point
    // ------------------------------------------------------------------

    /// Process one inbound SMS and return the reply text.
    ///
    /// Idempotent on `external_id`: the same gateway message is never
    /// processed twice. Also enforces the per-phone rate limit.
    pub async fn handle_inbound(&self, from: &Phone, text: &str, external_id: &str) -> String {
        match self.get_cached_response(external_id).await {
            Ok(Some(cached)) => return cached,
            Ok(None) => {}
            Err(e) => {
                tracing::error!(error = %e, "idempotency lookup failed");
                return "Internal error. Please try again later.".to_string();
            }
        }

        if let Err(e) = self.check_rate_limit(from).await {
            let reply = self.error_reply(e);
            let _ = self.store_response(external_id, &reply).await;
            return reply;
        }

        let reply = match self.process(from, text, external_id).await {
            Ok(reply) => reply,
            Err(e) => self.error_reply(e),
        };

        if let Err(e) = self.store_response(external_id, &reply).await {
            tracing::error!(error = %e, "failed to store processed message");
        }
        reply
    }

    async fn process(
        &self,
        from: &Phone,
        text: &str,
        external_id: &str,
    ) -> Result<String, ServiceError> {
        let cmd = parse_command(text, &self.config.default_country_code)
            .map_err(|e| ServiceError::Command(e.to_string()))?;

        match cmd {
            Command::Help => Ok(help_text()),
            Command::Join { name, pin } => match self.register(from, &name, &pin).await {
                Ok(acct) => Ok(format!(
                    "Account created for {} ({}). Balance: {}.",
                    acct.name, acct.phone, acct.balance
                )),
                Err(ServiceError::AccountAlreadyExists) => {
                    Ok("This number is already registered. Send HELP for commands.".to_string())
                }
                Err(e) => Err(e),
            },
            Command::Transfer { amount, to, pin } => {
                let receipt = self.transfer(from, &to, amount, &pin, external_id).await?;
                Ok(format!(
                    "Sent {} to {}. New balance: {}. Ref: {}",
                    format_cents(receipt.amount_cents),
                    receipt.to_phone,
                    format_cents(receipt.from_balance_cents),
                    receipt.reference_id
                ))
            }
            Command::Confirm { otp } => {
                let receipt = self.confirm_otp(from, &otp).await?;
                Ok(format!(
                    "Sent {} to {}. New balance: {}. Ref: {}",
                    format_cents(receipt.amount_cents),
                    receipt.to_phone,
                    format_cents(receipt.from_balance_cents),
                    receipt.reference_id
                ))
            }
            Command::Balance { pin } => {
                let acct = self.authenticate(from, &pin).await?;
                Ok(format!(
                    "Your balance is {} ({}).",
                    format_cents(acct.balance_cents),
                    acct.phone
                ))
            }
            Command::Statement { pin } => {
                let acct = self.authenticate(from, &pin).await?;
                let txns = self.statement(acct.id, self.config.statement_limit).await?;
                if txns.is_empty() {
                    Ok("No transactions yet.".to_string())
                } else {
                    let mut lines = vec![format!(
                        "Last {} transactions for {}:",
                        txns.len(),
                        acct.phone
                    )];
                    for t in txns {
                        let sign = if t.direction == "debit" { "-" } else { "+" };
                        lines.push(format!(
                            "{}{} {} {}",
                            sign,
                            t.amount,
                            t.counterparty,
                            short_time(&t.created_at)
                        ));
                    }
                    Ok(lines.join("\n"))
                }
            }
            Command::ChangePin { old_pin, new_pin } => {
                self.change_pin(from, &old_pin, &new_pin).await?;
                Ok("PIN changed successfully.".to_string())
            }
        }
    }

    // ------------------------------------------------------------------
    // Core operations
    // ------------------------------------------------------------------

    /// Execute a transfer between two accounts. Large transfers require an
    /// OTP confirmation and return [`ServiceError::OtpRequired`].
    pub async fn transfer(
        &self,
        from_phone: &Phone,
        to_phone: &Phone,
        amount: Money,
        pin: &str,
        external_id: &str,
    ) -> Result<TransferReceipt, ServiceError> {
        if from_phone == to_phone {
            return Err(ServiceError::SelfTransfer);
        }
        if amount.cents() > self.config.max_transfer_cents {
            return Err(ServiceError::ExceedsTransferLimit);
        }

        let mut tx = self.pool.begin().await?;

        let sender = Self::find_account_in_tx(&mut tx, from_phone)
            .await?
            .ok_or(ServiceError::AccountNotFound)?;
        if sender.account_type == "treasury" {
            return Err(ServiceError::AccountNotFound);
        }

        if let Some(locked_until) = &sender.locked_until {
            if !is_lock_expired(locked_until)? {
                return Err(ServiceError::AccountLocked);
            }
        }

        let pin_ok = security::verify_pin(pin, &sender.pin_hash)
            .map_err(|e| ServiceError::Security(e.to_string()))?;
        if !pin_ok {
            self.record_failed_pin(&mut tx, sender.id, sender.failed_pin_attempts)
                .await?;
            tx.commit().await?;
            return Err(ServiceError::InvalidPin);
        }

        let recipient = Self::find_account_in_tx(&mut tx, to_phone)
            .await?
            .ok_or(ServiceError::AccountNotFound)?;

        // Daily outgoing limit: per-account override or the global default.
        let daily_limit = sender
            .daily_limit_cents
            .unwrap_or(self.config.daily_limit_cents);
        let today_start = today_start_rfc3339();
        let outgoing: i64 = sqlx::query_scalar(
            "SELECT COALESCE(SUM(amount_cents), 0) FROM transactions
             WHERE from_account_id = ? AND kind = 'transfer'
               AND status = 'completed' AND created_at >= ?",
        )
        .bind(sender.id)
        .bind(&today_start)
        .fetch_one(&mut *tx)
        .await?;
        if outgoing + amount.cents() > daily_limit {
            tx.rollback().await?;
            return Err(ServiceError::ExceedsDailyLimit);
        }

        // Large transfers require an OTP confirmation step.
        if self.otp_required(amount.cents()) {
            tx.rollback().await?;
            self.create_pending_transfer(from_phone, sender.id, to_phone, amount.cents())
                .await?;
            return Err(ServiceError::OtpRequired);
        }

        let now = now_rfc3339();
        // A correct PIN clears any previous failed attempts / lock.
        sqlx::query(
            "UPDATE accounts SET failed_pin_attempts = 0, locked_until = NULL WHERE id = ?",
        )
        .bind(sender.id)
        .execute(&mut *tx)
        .await?;

        let (from_balance, _to_balance, _tx_id) = Self::apply_transfer(
            &mut tx,
            sender.id,
            recipient.id,
            amount.cents(),
            external_id,
            "transfer",
            &now,
        )
        .await?;

        Self::append_audit(
            &mut tx,
            "transfer",
            Some(from_phone.as_str()),
            &format!(
                "ref={external_id} from={from_phone} to={to_phone} amount_cents={}",
                amount.cents()
            ),
        )
        .await?;

        tx.commit().await?;

        Ok(TransferReceipt {
            reference_id: external_id.to_string(),
            amount_cents: amount.cents(),
            from_balance_cents: from_balance,
            to_phone: to_phone.to_string(),
        })
    }

    /// Confirm a pending large transfer with its OTP.
    pub async fn confirm_otp(
        &self,
        phone: &Phone,
        otp: &str,
    ) -> Result<TransferReceipt, ServiceError> {
        let mut tx = self.pool.begin().await?;

        let account = Self::find_account_in_tx(&mut tx, phone)
            .await?
            .ok_or(ServiceError::AccountNotFound)?;
        if account.account_type == "treasury" {
            return Err(ServiceError::AccountNotFound);
        }

        let pending = sqlx::query_as::<_, PendingRow>(
            "SELECT * FROM pending_transfers
             WHERE account_id = ? AND status = 'pending'
             ORDER BY id DESC LIMIT 1",
        )
        .bind(account.id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(ServiceError::OtpNotFound)?;

        if is_lock_expired(&pending.expires_at)? {
            sqlx::query("UPDATE pending_transfers SET status = 'expired' WHERE id = ?")
                .bind(pending.id)
                .execute(&mut *tx)
                .await?;
            tx.commit().await?;
            return Err(ServiceError::OtpExpired);
        }

        let otp_ok = security::verify_pin(otp, &pending.otp_hash)
            .map_err(|e| ServiceError::Security(e.to_string()))?;
        if !otp_ok {
            let attempts = pending.attempts + 1;
            if attempts >= self.config.otp_max_attempts {
                sqlx::query(
                    "UPDATE pending_transfers SET status = 'cancelled', attempts = ? WHERE id = ?",
                )
                .bind(attempts)
                .bind(pending.id)
                .execute(&mut *tx)
                .await?;
            } else {
                sqlx::query("UPDATE pending_transfers SET attempts = ? WHERE id = ?")
                    .bind(attempts)
                    .bind(pending.id)
                    .execute(&mut *tx)
                    .await?;
            }
            tx.commit().await?;
            return Err(ServiceError::InvalidOtp);
        }

        let recipient = sqlx::query_as::<_, AccountRow>("SELECT * FROM accounts WHERE phone = ?")
            .bind(&pending.to_phone)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(ServiceError::AccountNotFound)?;

        // Re-check the daily limit at confirmation time.
        let daily_limit = account
            .daily_limit_cents
            .unwrap_or(self.config.daily_limit_cents);
        let today_start = today_start_rfc3339();
        let outgoing: i64 = sqlx::query_scalar(
            "SELECT COALESCE(SUM(amount_cents), 0) FROM transactions
             WHERE from_account_id = ? AND kind = 'transfer'
               AND status = 'completed' AND created_at >= ?",
        )
        .bind(account.id)
        .bind(&today_start)
        .fetch_one(&mut *tx)
        .await?;
        if outgoing + pending.amount_cents > daily_limit {
            tx.rollback().await?;
            return Err(ServiceError::ExceedsDailyLimit);
        }

        sqlx::query("UPDATE pending_transfers SET status = 'completed' WHERE id = ?")
            .bind(pending.id)
            .execute(&mut *tx)
            .await?;

        let now = now_rfc3339();
        let reference = format!("otp-{}", pending.id);
        let (from_balance, _to_balance, _tx_id) = Self::apply_transfer(
            &mut tx,
            account.id,
            recipient.id,
            pending.amount_cents,
            &reference,
            "transfer",
            &now,
        )
        .await?;

        Self::append_audit(
            &mut tx,
            "transfer_otp_confirmed",
            Some(phone.as_str()),
            &format!("ref={reference} amount_cents={}", pending.amount_cents),
        )
        .await?;
        tx.commit().await?;

        Ok(TransferReceipt {
            reference_id: reference,
            amount_cents: pending.amount_cents,
            from_balance_cents: from_balance,
            to_phone: pending.to_phone,
        })
    }

    /// Authenticate a phone + PIN, enforcing the lockout policy.
    async fn authenticate(&self, phone: &Phone, pin: &str) -> Result<AccountRow, ServiceError> {
        let mut tx = self.pool.begin().await?;

        let acct = sqlx::query_as::<_, AccountRow>("SELECT * FROM accounts WHERE phone = ?")
            .bind(phone.as_str())
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(ServiceError::AccountNotFound)?;
        if acct.account_type == "treasury" {
            return Err(ServiceError::AccountNotFound);
        }

        if let Some(locked_until) = &acct.locked_until {
            if !is_lock_expired(locked_until)? {
                return Err(ServiceError::AccountLocked);
            }
        }

        let pin_ok = security::verify_pin(pin, &acct.pin_hash)
            .map_err(|e| ServiceError::Security(e.to_string()))?;
        if !pin_ok {
            self.record_failed_pin(&mut tx, acct.id, acct.failed_pin_attempts)
                .await?;
            tx.commit().await?;
            return Err(ServiceError::InvalidPin);
        }

        if acct.failed_pin_attempts != 0 || acct.locked_until.is_some() {
            sqlx::query(
                "UPDATE accounts SET failed_pin_attempts = 0, locked_until = NULL, updated_at = ?
                 WHERE id = ?",
            )
            .bind(now_rfc3339())
            .bind(acct.id)
            .execute(&mut *tx)
            .await?;
            tx.commit().await?;
        }

        Ok(acct)
    }

    async fn change_pin(
        &self,
        phone: &Phone,
        old_pin: &str,
        new_pin: &str,
    ) -> Result<(), ServiceError> {
        security::validate_pin_format(new_pin)
            .map_err(|e| ServiceError::InvalidPinFormat(e.to_string()))?;
        let acct = self.authenticate(phone, old_pin).await?;
        let new_hash =
            security::hash_pin(new_pin).map_err(|e| ServiceError::Security(e.to_string()))?;

        sqlx::query("UPDATE accounts SET pin_hash = ?, updated_at = ? WHERE id = ?")
            .bind(&new_hash)
            .bind(now_rfc3339())
            .bind(acct.id)
            .execute(&self.pool)
            .await?;

        self.audit("pin_changed", Some(phone.as_str()), "pin changed")
            .await?;
        Ok(())
    }

    async fn statement(
        &self,
        account_id: i64,
        limit: i64,
    ) -> Result<Vec<TransactionView>, ServiceError> {
        let rows: Vec<StatementRow> = sqlx::query_as::<_, StatementRow>(
            "SELECT t.reference_id, t.amount_cents, t.status, t.created_at,
                    t.from_account_id,
                    fa.phone AS from_phone, ta.phone AS to_phone
             FROM transactions t
             JOIN accounts fa ON fa.id = t.from_account_id
             JOIN accounts ta ON ta.id = t.to_account_id
             WHERE t.from_account_id = ? OR t.to_account_id = ?
             ORDER BY t.created_at DESC, t.id DESC
             LIMIT ?",
        )
        .bind(account_id)
        .bind(account_id)
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;

        Ok(rows
            .into_iter()
            .map(|r| {
                let is_debit = r.from_account_id == account_id;
                TransactionView {
                    reference_id: r.reference_id,
                    direction: if is_debit {
                        "debit".into()
                    } else {
                        "credit".into()
                    },
                    amount: format_cents(r.amount_cents),
                    amount_cents: r.amount_cents,
                    counterparty: if is_debit { r.to_phone } else { r.from_phone },
                    status: r.status,
                    created_at: r.created_at,
                }
            })
            .collect())
    }

    // ------------------------------------------------------------------
    // Internals
    // ------------------------------------------------------------------

    /// Debit `from_id` and credit `to_id` atomically inside `tx`.
    /// Returns `(from_balance_after, to_balance_after, transaction_id)`.
    #[allow(clippy::too_many_arguments)]
    async fn apply_transfer(
        tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
        from_id: i64,
        to_id: i64,
        amount_cents: i64,
        reference: &str,
        kind: &str,
        now: &str,
    ) -> Result<(i64, i64, i64), ServiceError> {
        // Conditional debit: only succeeds if the balance is sufficient.
        let debit = sqlx::query(
            "UPDATE accounts SET balance_cents = balance_cents - ?, updated_at = ?
             WHERE id = ? AND balance_cents >= ?",
        )
        .bind(amount_cents)
        .bind(now)
        .bind(from_id)
        .bind(amount_cents)
        .execute(&mut **tx)
        .await?;
        if debit.rows_affected() == 0 {
            return Err(ServiceError::InsufficientFunds);
        }
        let from_balance: i64 =
            sqlx::query_scalar("SELECT balance_cents FROM accounts WHERE id = ?")
                .bind(from_id)
                .fetch_one(&mut **tx)
                .await?;

        sqlx::query(
            "UPDATE accounts SET balance_cents = balance_cents + ?, updated_at = ? WHERE id = ?",
        )
        .bind(amount_cents)
        .bind(now)
        .bind(to_id)
        .execute(&mut **tx)
        .await?;
        let to_balance: i64 = sqlx::query_scalar("SELECT balance_cents FROM accounts WHERE id = ?")
            .bind(to_id)
            .fetch_one(&mut **tx)
            .await?;

        let tx_res = sqlx::query(
            "INSERT INTO transactions
               (reference_id, from_account_id, to_account_id, amount_cents, kind, status, created_at)
             VALUES (?, ?, ?, ?, ?, 'completed', ?)",
        )
        .bind(reference)
        .bind(from_id)
        .bind(to_id)
        .bind(amount_cents)
        .bind(kind)
        .bind(now)
        .execute(&mut **tx)
        .await;

        let tx_id = match tx_res {
            Ok(r) => r.last_insert_rowid(),
            Err(sqlx::Error::Database(db_err)) if db_err.is_unique_violation() => {
                return Err(ServiceError::DuplicateReference);
            }
            Err(e) => return Err(ServiceError::Database(e)),
        };

        sqlx::query(
            "INSERT INTO ledger_entries
               (transaction_id, account_id, direction, amount_cents, balance_after_cents, created_at)
             VALUES (?, ?, 'debit', ?, ?, ?)",
        )
        .bind(tx_id)
        .bind(from_id)
        .bind(amount_cents)
        .bind(from_balance)
        .bind(now)
        .execute(&mut **tx)
        .await?;

        sqlx::query(
            "INSERT INTO ledger_entries
               (transaction_id, account_id, direction, amount_cents, balance_after_cents, created_at)
             VALUES (?, ?, 'credit', ?, ?, ?)",
        )
        .bind(tx_id)
        .bind(to_id)
        .bind(amount_cents)
        .bind(to_balance)
        .bind(now)
        .execute(&mut **tx)
        .await?;

        Ok((from_balance, to_balance, tx_id))
    }

    async fn find_account_in_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
        phone: &Phone,
    ) -> Result<Option<AccountRow>, sqlx::Error> {
        sqlx::query_as::<_, AccountRow>("SELECT * FROM accounts WHERE phone = ?")
            .bind(phone.as_str())
            .fetch_optional(&mut **tx)
            .await
    }

    async fn get_account_by_phone(&self, phone: &Phone) -> Result<AccountRow, ServiceError> {
        sqlx::query_as::<_, AccountRow>("SELECT * FROM accounts WHERE phone = ?")
            .bind(phone.as_str())
            .fetch_optional(&self.pool)
            .await?
            .ok_or(ServiceError::AccountNotFound)
    }

    async fn record_failed_pin(
        &self,
        tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
        account_id: i64,
        current_attempts: i64,
    ) -> Result<(), sqlx::Error> {
        let new_attempts = current_attempts + 1;
        let now = now_rfc3339();
        if new_attempts >= self.config.max_pin_attempts {
            let locked_until =
                chrono::Utc::now() + chrono::Duration::seconds(self.config.lock_duration_secs);
            sqlx::query(
                "UPDATE accounts SET failed_pin_attempts = ?, locked_until = ?, updated_at = ?
                 WHERE id = ?",
            )
            .bind(new_attempts)
            .bind(locked_until.to_rfc3339())
            .bind(&now)
            .bind(account_id)
            .execute(&mut **tx)
            .await?;
        } else {
            sqlx::query("UPDATE accounts SET failed_pin_attempts = ?, updated_at = ? WHERE id = ?")
                .bind(new_attempts)
                .bind(&now)
                .bind(account_id)
                .execute(&mut **tx)
                .await?;
        }
        Ok(())
    }

    fn otp_required(&self, amount_cents: i64) -> bool {
        self.config.otp_threshold_cents > 0 && amount_cents >= self.config.otp_threshold_cents
    }

    /// Create a pending transfer, store its hashed OTP, and deliver the OTP
    /// through the gateway (if one is configured).
    async fn create_pending_transfer(
        &self,
        sender_phone: &Phone,
        account_id: i64,
        to_phone: &Phone,
        amount_cents: i64,
    ) -> Result<(), ServiceError> {
        let otp = generate_otp();
        let otp_hash =
            security::hash_pin(&otp).map_err(|e| ServiceError::Security(e.to_string()))?;
        let now = chrono::Utc::now();
        let expires_at = (now + chrono::Duration::seconds(self.config.otp_ttl_secs)).to_rfc3339();

        let mut tx = self.pool.begin().await?;
        // Supersede any earlier pending transfer for this account.
        sqlx::query(
            "UPDATE pending_transfers SET status = 'superseded'
             WHERE account_id = ? AND status = 'pending'",
        )
        .bind(account_id)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "INSERT INTO pending_transfers
               (account_id, to_phone, amount_cents, otp_hash, attempts, expires_at, status, created_at)
             VALUES (?, ?, ?, ?, 0, ?, 'pending', ?)",
        )
        .bind(account_id)
        .bind(to_phone.as_str())
        .bind(amount_cents)
        .bind(&otp_hash)
        .bind(&expires_at)
        .bind(now.to_rfc3339())
        .execute(&mut *tx)
        .await?;
        Self::append_audit(
            &mut tx,
            "otp_requested",
            Some(sender_phone.as_str()),
            &format!("account_id={account_id} amount_cents={amount_cents}"),
        )
        .await?;
        tx.commit().await?;

        if let Some(gw) = &self.gateway {
            let minutes = (self.config.otp_ttl_secs / 60).max(1);
            let message =
                format!("SMS Bank: your confirmation code is {otp}. It expires in {minutes} min.");
            if let Err(e) = gw.send(sender_phone, &message).await {
                tracing::error!(error = %e, "failed to send OTP SMS");
            }
        }
        Ok(())
    }

    /// Sliding-window per-phone rate limit. Records the message if allowed.
    async fn check_rate_limit(&self, phone: &Phone) -> Result<(), ServiceError> {
        if self.config.rate_limit_max <= 0 {
            return Ok(());
        }
        let window_start = (chrono::Utc::now()
            - chrono::Duration::seconds(self.config.rate_limit_window_secs))
        .to_rfc3339();
        let count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM rate_limit_events WHERE phone = ? AND created_at >= ?",
        )
        .bind(phone.as_str())
        .bind(&window_start)
        .fetch_one(&self.pool)
        .await?;
        if count >= self.config.rate_limit_max {
            return Err(ServiceError::RateLimited);
        }
        sqlx::query("INSERT INTO rate_limit_events (phone, created_at) VALUES (?, ?)")
            .bind(phone.as_str())
            .bind(now_rfc3339())
            .execute(&self.pool)
            .await?;
        let _ = sqlx::query("DELETE FROM rate_limit_events WHERE phone = ? AND created_at < ?")
            .bind(phone.as_str())
            .bind(&window_start)
            .execute(&self.pool)
            .await;
        Ok(())
    }

    async fn get_cached_response(&self, external_id: &str) -> Result<Option<String>, sqlx::Error> {
        sqlx::query_scalar("SELECT response FROM processed_messages WHERE external_id = ?")
            .bind(external_id)
            .fetch_optional(&self.pool)
            .await
    }

    async fn store_response(&self, external_id: &str, response: &str) -> Result<(), sqlx::Error> {
        sqlx::query(
            "INSERT OR IGNORE INTO processed_messages (external_id, response, created_at)
             VALUES (?, ?, ?)",
        )
        .bind(external_id)
        .bind(response)
        .bind(now_rfc3339())
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Append a standalone audit entry (own transaction).
    async fn audit(
        &self,
        event_type: &str,
        actor_phone: Option<&str>,
        detail: &str,
    ) -> Result<(), ServiceError> {
        let mut tx = self.pool.begin().await?;
        Self::append_audit(&mut tx, event_type, actor_phone, detail).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Append an audit entry within `tx`, chaining it to the previous hash.
    async fn append_audit(
        tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
        event_type: &str,
        actor_phone: Option<&str>,
        detail: &str,
    ) -> Result<(), sqlx::Error> {
        let prev_hash: Option<String> =
            sqlx::query_scalar("SELECT entry_hash FROM audit_log ORDER BY id DESC LIMIT 1")
                .fetch_optional(&mut **tx)
                .await?;
        let prev_hash = prev_hash.unwrap_or_else(|| "0".repeat(64));
        let now = now_rfc3339();
        let entry_hash = compute_entry_hash(&prev_hash, event_type, detail, &now);

        sqlx::query(
            "INSERT INTO audit_log (event_type, actor_phone, detail, prev_hash, entry_hash, created_at)
             VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(event_type)
        .bind(actor_phone)
        .bind(detail)
        .bind(&prev_hash)
        .bind(&entry_hash)
        .bind(&now)
        .execute(&mut **tx)
        .await?;
        Ok(())
    }

    /// Create the treasury account (and its genesis issuance) if missing.
    async fn ensure_treasury(&self) -> Result<AccountRow, ServiceError> {
        let treasury_phone = Phone::from_normalized(TREASURY_PHONE);
        if let Some(acct) =
            sqlx::query_as::<_, AccountRow>("SELECT * FROM accounts WHERE phone = ?")
                .bind(treasury_phone.as_str())
                .fetch_optional(&self.pool)
                .await?
        {
            return Ok(acct);
        }

        let pin_hash =
            security::hash_pin("000000").map_err(|e| ServiceError::Security(e.to_string()))?;
        let now = now_rfc3339();
        let mut tx = self.pool.begin().await?;

        // Re-check inside the transaction to avoid a race.
        if let Some(acct) =
            sqlx::query_as::<_, AccountRow>("SELECT * FROM accounts WHERE phone = ?")
                .bind(treasury_phone.as_str())
                .fetch_optional(&mut *tx)
                .await?
        {
            tx.commit().await?;
            return Ok(acct);
        }

        let res = sqlx::query(
            "INSERT INTO accounts
               (phone, name, pin_hash, balance_cents, account_type, kyc_status,
                failed_pin_attempts, created_at, updated_at)
             VALUES (?, 'Treasury', ?, ?, 'treasury', 'verified', 0, ?, ?)",
        )
        .bind(treasury_phone.as_str())
        .bind(&pin_hash)
        .bind(TREASURY_INITIAL_CENTS)
        .bind(&now)
        .bind(&now)
        .execute(&mut *tx)
        .await?;
        let treasury_id = res.last_insert_rowid();

        // Genesis issuance: the initial money supply enters the system.
        let genesis_res = sqlx::query(
            "INSERT INTO transactions
               (reference_id, from_account_id, to_account_id, amount_cents, kind, status, created_at)
             VALUES (?, ?, ?, ?, 'genesis', 'completed', ?)",
        )
        .bind(format!("genesis-{treasury_id}"))
        .bind(treasury_id)
        .bind(treasury_id)
        .bind(TREASURY_INITIAL_CENTS)
        .bind(&now)
        .execute(&mut *tx)
        .await?;
        let genesis_id = genesis_res.last_insert_rowid();

        sqlx::query(
            "INSERT INTO ledger_entries
               (transaction_id, account_id, direction, amount_cents, balance_after_cents, created_at)
             VALUES (?, ?, 'credit', ?, ?, ?)",
        )
        .bind(genesis_id)
        .bind(treasury_id)
        .bind(TREASURY_INITIAL_CENTS)
        .bind(TREASURY_INITIAL_CENTS)
        .bind(&now)
        .execute(&mut *tx)
        .await?;

        Self::append_audit(
            &mut tx,
            "treasury_genesis",
            None,
            &format!("initial_supply_cents={TREASURY_INITIAL_CENTS}"),
        )
        .await?;

        tx.commit().await?;

        sqlx::query_as::<_, AccountRow>("SELECT * FROM accounts WHERE phone = ?")
            .bind(treasury_phone.as_str())
            .fetch_one(&self.pool)
            .await
            .map_err(ServiceError::Database)
    }

    fn error_reply(&self, e: ServiceError) -> String {
        match e {
            ServiceError::AccountNotFound => {
                "Account not found. Send JOIN <name> <pin> to register.".to_string()
            }
            ServiceError::AccountAlreadyExists => "This number is already registered.".to_string(),
            ServiceError::InsufficientFunds => "Insufficient funds.".to_string(),
            ServiceError::InvalidPin => "Invalid PIN.".to_string(),
            ServiceError::AccountLocked => {
                "Account temporarily locked after too many attempts. Try again later.".to_string()
            }
            ServiceError::ExceedsTransferLimit => {
                "Amount exceeds the per-transaction limit.".to_string()
            }
            ServiceError::ExceedsDailyLimit => "Amount exceeds the daily limit.".to_string(),
            ServiceError::SelfTransfer => "Cannot transfer to the same account.".to_string(),
            ServiceError::InvalidPinFormat(_) => "PIN must be 4 to 6 digits.".to_string(),
            ServiceError::InvalidName => "Invalid name.".to_string(),
            ServiceError::Command(msg) => {
                format!("Invalid command. {msg}. Send HELP for usage.")
            }
            ServiceError::DuplicateReference => "This message was already processed.".to_string(),
            ServiceError::OtpRequired => {
                "Confirmation required. An OTP was sent to your phone; reply CONFIRM <code>."
                    .to_string()
            }
            ServiceError::OtpNotFound => "No pending transfer to confirm.".to_string(),
            ServiceError::OtpExpired => "OTP expired. Please start the transfer again.".to_string(),
            ServiceError::InvalidOtp => "Invalid OTP.".to_string(),
            ServiceError::RateLimited => {
                "Too many messages. Please wait and try again.".to_string()
            }
            other @ (ServiceError::Database(_)
            | ServiceError::Security(_)
            | ServiceError::Internal(_)) => {
                tracing::error!(error = %other, "internal service error");
                "Internal error. Please try again later.".to_string()
            }
        }
    }
}

fn to_account_view(a: &AccountRow) -> AccountView {
    AccountView {
        phone: a.phone.clone(),
        name: a.name.clone(),
        balance: format_cents(a.balance_cents),
        balance_cents: a.balance_cents,
        account_type: a.account_type.clone(),
        kyc_status: a.kyc_status.clone(),
        daily_limit_cents: a.daily_limit_cents,
    }
}

fn help_text() -> String {
    "SMS Bank commands:\n\
     JOIN <name> <pin> - register\n\
     TRF <amount> <phone> <pin> - transfer\n\
     CONFIRM <otp> - confirm a large transfer\n\
     BAL <pin> - balance\n\
     STMT <pin> - statement\n\
     PIN <old> <new> - change PIN\n\
     HELP - this help"
        .to_string()
}

fn generate_otp() -> String {
    use rand_core::{OsRng, RngCore};
    let mut buf = [0u8; 4];
    OsRng.fill_bytes(&mut buf);
    let n = u32::from_le_bytes(buf) % 1_000_000;
    format!("{:06}", n)
}

fn now_rfc3339() -> String {
    chrono::Utc::now().to_rfc3339()
}

fn today_start_rfc3339() -> String {
    let now = chrono::Utc::now();
    let start = now.date_naive().and_hms_opt(0, 0, 0).unwrap();
    chrono::DateTime::<chrono::Utc>::from_naive_utc_and_offset(start, chrono::Utc).to_rfc3339()
}

fn is_lock_expired(locked_until: &str) -> Result<bool, ServiceError> {
    let until = chrono::DateTime::parse_from_rfc3339(locked_until)
        .map_err(|e| ServiceError::Internal(format!("bad timestamp: {e}")))?
        .with_timezone(&chrono::Utc);
    Ok(chrono::Utc::now() >= until)
}

/// Shorten an RFC3339 timestamp to `YYYY-MM-DD HH:MM` for SMS replies.
fn short_time(rfc3339: &str) -> String {
    rfc3339
        .get(0..16)
        .map(|s| s.replace('T', " "))
        .unwrap_or_else(|| rfc3339.to_string())
}

fn compute_entry_hash(prev_hash: &str, event_type: &str, detail: &str, created_at: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(prev_hash.as_bytes());
    hasher.update(b"|");
    hasher.update(event_type.as_bytes());
    hasher.update(b"|");
    hasher.update(detail.as_bytes());
    hasher.update(b"|");
    hasher.update(created_at.as_bytes());
    hex::encode(hasher.finalize())
}
