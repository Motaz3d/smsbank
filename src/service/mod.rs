//! Banking business logic.

pub mod banking;

pub use banking::{AccountView, BankingService, ServiceError, TransactionView, TransferReceipt};
