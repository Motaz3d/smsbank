//! End-to-end integration tests for the banking engine.

use std::sync::Arc;

use smsbank::config::{Config, GatewayKind};
use smsbank::domain::{Money, Phone};
use smsbank::service::BankingService;

fn test_config() -> Config {
    Config {
        database_url: "sqlite::memory:".to_string(),
        bind_addr: "127.0.0.1:0".to_string(),
        gateway: GatewayKind::Mock,
        default_country_code: "+250".to_string(),
        max_transfer_cents: 5000 * 100,
        daily_limit_cents: 5000 * 100,
        statement_limit: 5,
        max_pin_attempts: 3,
        lock_duration_secs: 900,
        twilio_account_sid: None,
        twilio_auth_token: None,
        twilio_from: None,
        at_username: None,
        at_api_key: None,
        at_from: None,
    }
}

async fn setup() -> BankingService {
    let pool = smsbank::db::connect_and_migrate("sqlite::memory:")
        .await
        .expect("connect in-memory db");
    BankingService::new(pool, Arc::new(test_config()))
}

fn phone(s: &str) -> Phone {
    Phone::parse(s, "+250").unwrap()
}

async fn fund(svc: &BankingService, p: &str, amount: &str) {
    let ph = phone(p);
    let amt = Money::parse(amount).unwrap();
    let reference = format!("fund-{}", uuid::Uuid::new_v4());
    svc.deposit(&ph, amt, &reference).await.unwrap();
}

#[tokio::test]
async fn full_transfer_flow() {
    let svc = setup().await;
    let alice = phone("+250700000001");
    let bob = phone("+250700000002");

    svc.register(&alice, "Alice", "1234").await.unwrap();
    svc.register(&bob, "Bob", "1234").await.unwrap();
    fund(&svc, "+250700000001", "5000").await;

    let reply = svc
        .handle_inbound(&alice, "TRF 2500 +250700000002 1234", "msg-1")
        .await;
    assert!(reply.contains("Sent 2500.00"), "unexpected reply: {reply}");

    let a = svc.get_account(&alice).await.unwrap();
    let b = svc.get_account(&bob).await.unwrap();
    assert_eq!(a.balance_cents, 5000 * 100 - 2500 * 100);
    assert_eq!(b.balance_cents, 2500 * 100);
}

#[tokio::test]
async fn idempotent_message_is_not_double_charged() {
    let svc = setup().await;
    let alice = phone("+250700000001");
    let bob = phone("+250700000002");
    svc.register(&alice, "Alice", "1234").await.unwrap();
    svc.register(&bob, "Bob", "1234").await.unwrap();
    fund(&svc, "+250700000001", "5000").await;

    let first = svc
        .handle_inbound(&alice, "TRF 1000 +250700000002 1234", "dup-1")
        .await;
    let second = svc
        .handle_inbound(&alice, "TRF 1000 +250700000002 1234", "dup-1")
        .await;
    assert_eq!(first, second);

    // Charged once only.
    assert_eq!(
        svc.get_account(&alice).await.unwrap().balance_cents,
        4000 * 100
    );
    assert_eq!(
        svc.get_account(&bob).await.unwrap().balance_cents,
        1000 * 100
    );
}

#[tokio::test]
async fn insufficient_funds_rejected() {
    let svc = setup().await;
    let alice = phone("+250700000001");
    let bob = phone("+250700000002");
    svc.register(&alice, "Alice", "1234").await.unwrap();
    svc.register(&bob, "Bob", "1234").await.unwrap();
    fund(&svc, "+250700000001", "100").await;

    let reply = svc
        .handle_inbound(&alice, "TRF 500 +250700000002 1234", "m1")
        .await;
    assert!(reply.contains("Insufficient"), "reply: {reply}");
    assert_eq!(
        svc.get_account(&alice).await.unwrap().balance_cents,
        100 * 100
    );
    assert_eq!(svc.get_account(&bob).await.unwrap().balance_cents, 0);
}

#[tokio::test]
async fn wrong_pin_locks_account() {
    let svc = setup().await;
    let alice = phone("+250700000001");
    svc.register(&alice, "Alice", "1234").await.unwrap();
    fund(&svc, "+250700000001", "100").await;

    for i in 0..3 {
        let reply = svc
            .handle_inbound(&alice, "BAL 0000", &format!("bad-{i}"))
            .await;
        assert!(reply.contains("Invalid PIN"), "reply: {reply}");
    }

    // Even the correct PIN is now rejected until the lock expires.
    let reply = svc.handle_inbound(&alice, "BAL 1234", "after-lock").await;
    assert!(reply.contains("locked"), "reply: {reply}");
}

#[tokio::test]
async fn change_pin_flow() {
    let svc = setup().await;
    let alice = phone("+250700000001");
    svc.register(&alice, "Alice", "1234").await.unwrap();
    fund(&svc, "+250700000001", "100").await;

    let reply = svc.handle_inbound(&alice, "PIN 1234 5678", "chg-1").await;
    assert!(reply.contains("changed"), "reply: {reply}");

    let bal_new = svc.handle_inbound(&alice, "BAL 5678", "bal-new").await;
    assert!(bal_new.contains("100.00"), "reply: {bal_new}");

    let bal_old = svc.handle_inbound(&alice, "BAL 1234", "bal-old").await;
    assert!(bal_old.contains("Invalid PIN"), "reply: {bal_old}");
}

#[tokio::test]
async fn daily_limit_enforced() {
    let svc = setup().await;
    let alice = phone("+250700000001");
    let bob = phone("+250700000002");
    svc.register(&alice, "Alice", "1234").await.unwrap();
    svc.register(&bob, "Bob", "1234").await.unwrap();
    fund(&svc, "+250700000001", "9000").await;

    // Daily limit is 5000; each transfer is 1000.
    for i in 1..=5 {
        let reply = svc
            .handle_inbound(&alice, "TRF 1000 +250700000002 1234", &format!("d{i}"))
            .await;
        assert!(reply.contains("Sent"), "transfer {i} failed: {reply}");
    }

    let reply = svc
        .handle_inbound(&alice, "TRF 1 +250700000002 1234", "d6")
        .await;
    assert!(reply.contains("daily limit"), "reply: {reply}");
}

#[tokio::test]
async fn statement_lists_transactions() {
    let svc = setup().await;
    let alice = phone("+250700000001");
    let bob = phone("+250700000002");
    svc.register(&alice, "Alice", "1234").await.unwrap();
    svc.register(&bob, "Bob", "1234").await.unwrap();
    fund(&svc, "+250700000001", "5000").await;
    svc.handle_inbound(&alice, "TRF 2500 +250700000002 1234", "s1")
        .await;

    let stmt = svc.handle_inbound(&alice, "STMT 1234", "s2").await;
    assert!(stmt.contains("-2500.00"), "stmt: {stmt}");
    assert!(stmt.contains("+250700000002"), "stmt: {stmt}");
}

#[tokio::test]
async fn ledger_is_balanced_for_transfers() {
    let svc = setup().await;
    let alice = phone("+250700000001");
    let bob = phone("+250700000002");
    svc.register(&alice, "Alice", "1234").await.unwrap();
    svc.register(&bob, "Bob", "1234").await.unwrap();
    fund(&svc, "+250700000001", "5000").await;
    svc.handle_inbound(&alice, "TRF 2500 +250700000002 1234", "lb-1")
        .await;

    let (debits, credits): (i64, i64) = sqlx::query_as(
        "SELECT
            COALESCE(SUM(CASE WHEN le.direction = 'debit'  THEN le.amount_cents ELSE 0 END), 0),
            COALESCE(SUM(CASE WHEN le.direction = 'credit' THEN le.amount_cents ELSE 0 END), 0)
         FROM ledger_entries le
         JOIN transactions t ON t.id = le.transaction_id
         WHERE t.kind = 'transfer'",
    )
    .fetch_one(svc.pool())
    .await
    .unwrap();

    assert_eq!(debits, credits, "double-entry ledger must balance");
    assert_eq!(debits, 2500 * 100);
}

#[tokio::test]
async fn audit_log_is_hash_chained() {
    let svc = setup().await;
    let alice = phone("+250700000001");
    svc.register(&alice, "Alice", "1234").await.unwrap();
    fund(&svc, "+250700000001", "100").await;

    let rows: Vec<(String, String, String, String, String)> = sqlx::query_as(
        "SELECT event_type, detail, prev_hash, entry_hash, created_at
         FROM audit_log ORDER BY id ASC",
    )
    .fetch_all(svc.pool())
    .await
    .unwrap();

    assert!(rows.len() >= 2, "expected audit entries");
    assert_eq!(rows[0].2, "0".repeat(64), "genesis prev_hash");
    for i in 1..rows.len() {
        assert_eq!(
            rows[i].2,
            rows[i - 1].3,
            "each prev_hash must equal the previous entry_hash"
        );
    }
}
