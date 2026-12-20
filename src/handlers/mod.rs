//! HTTP surface: the SMS webhook and the REST API.

pub mod api;
pub mod sms;

use std::sync::Arc;

use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{json, Value};

use crate::gateway::SmsGateway;
use crate::service::BankingService;

/// Shared application state handed to every handler.
#[derive(Clone)]
pub struct AppState {
    pub service: Arc<BankingService>,
    pub gateway: Arc<dyn SmsGateway>,
}

/// Build the Axum router for the whole HTTP surface.
pub fn build_router(state: AppState) -> Router {
    Router::new()
        .route("/healthz", get(healthz))
        .route("/sms/inbound", post(sms::inbound))
        .route("/api/v1/accounts", post(api::create_account))
        .route("/api/v1/accounts/balance", post(api::balance))
        .route("/api/v1/accounts/statement", post(api::statement))
        .route("/api/v1/accounts/daily-limit", post(api::set_daily_limit))
        .route("/api/v1/transfers", post(api::transfer))
        .route("/api/v1/transfers/confirm", post(api::confirm))
        .layer(tower_http::trace::TraceLayer::new_for_http())
        .with_state(state)
}

async fn healthz() -> Json<Value> {
    Json(json!({ "status": "ok" }))
}
