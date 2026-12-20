use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use super::AppState;
use crate::domain::{Money, Phone};
use crate::service::ServiceError;

#[derive(Debug, Deserialize)]
pub struct CreateAccountRequest {
    pub phone: String,
    pub name: String,
    pub pin: String,
}

/// `POST /api/v1/accounts` — create an account.
pub async fn create_account(
    State(state): State<AppState>,
    Json(req): Json<CreateAccountRequest>,
) -> Response {
    let cc = &state.service.config().default_country_code;
    let phone = match Phone::parse(&req.phone, cc) {
        Ok(p) => p,
        Err(e) => return api_error(StatusCode::BAD_REQUEST, e.to_string()),
    };
    match state.service.register(&phone, &req.name, &req.pin).await {
        Ok(acct) => (StatusCode::CREATED, Json(acct)).into_response(),
        Err(e) => service_error_response(e),
    }
}

#[derive(Debug, Deserialize)]
pub struct BalanceRequest {
    pub phone: String,
    pub pin: String,
}

/// `POST /api/v1/accounts/balance` — authenticated balance lookup.
pub async fn balance(State(state): State<AppState>, Json(req): Json<BalanceRequest>) -> Response {
    let cc = &state.service.config().default_country_code;
    let phone = match Phone::parse(&req.phone, cc) {
        Ok(p) => p,
        Err(e) => return api_error(StatusCode::BAD_REQUEST, e.to_string()),
    };
    match state.service.balance(&phone, &req.pin).await {
        Ok(acct) => (StatusCode::OK, Json(acct)).into_response(),
        Err(e) => service_error_response(e),
    }
}

#[derive(Debug, Deserialize)]
pub struct StatementRequest {
    pub phone: String,
    pub pin: String,
    #[serde(default)]
    pub limit: Option<i64>,
}

/// `POST /api/v1/accounts/statement` — authenticated statement lookup.
pub async fn statement(
    State(state): State<AppState>,
    Json(req): Json<StatementRequest>,
) -> Response {
    let cc = &state.service.config().default_country_code;
    let phone = match Phone::parse(&req.phone, cc) {
        Ok(p) => p,
        Err(e) => return api_error(StatusCode::BAD_REQUEST, e.to_string()),
    };
    match state
        .service
        .statement_view(&phone, &req.pin, req.limit)
        .await
    {
        Ok(txns) => (StatusCode::OK, Json(txns)).into_response(),
        Err(e) => service_error_response(e),
    }
}

#[derive(Debug, Deserialize)]
pub struct TransferRequest {
    pub from: String,
    pub to: String,
    /// Amount in major units as a string, e.g. `"2500"` or `"2500.50"`.
    pub amount: String,
    pub pin: String,
    #[serde(default)]
    pub external_id: Option<String>,
}

/// `POST /api/v1/transfers` — execute a transfer.
pub async fn transfer(State(state): State<AppState>, Json(req): Json<TransferRequest>) -> Response {
    let cc = &state.service.config().default_country_code;
    let from = match Phone::parse(&req.from, cc) {
        Ok(p) => p,
        Err(e) => return api_error(StatusCode::BAD_REQUEST, e.to_string()),
    };
    let to = match Phone::parse(&req.to, cc) {
        Ok(p) => p,
        Err(e) => return api_error(StatusCode::BAD_REQUEST, e.to_string()),
    };
    let amount = match Money::parse(&req.amount) {
        Ok(m) => m,
        Err(e) => return api_error(StatusCode::BAD_REQUEST, e.to_string()),
    };
    let external_id = req
        .external_id
        .unwrap_or_else(|| Uuid::new_v4().to_string());

    match state
        .service
        .transfer(&from, &to, amount, &req.pin, &external_id)
        .await
    {
        Ok(receipt) => (
            StatusCode::OK,
            Json(json!({
                "reference_id": receipt.reference_id,
                "amount_cents": receipt.amount_cents,
                "from_balance_cents": receipt.from_balance_cents,
                "to": receipt.to_phone,
            })),
        )
            .into_response(),
        Err(e) => service_error_response(e),
    }
}

fn api_error(status: StatusCode, message: String) -> Response {
    (status, Json(json!({ "error": message }))).into_response()
}

fn service_error_response(e: ServiceError) -> Response {
    let status = match &e {
        ServiceError::AccountNotFound => StatusCode::NOT_FOUND,
        ServiceError::AccountAlreadyExists | ServiceError::DuplicateReference => {
            StatusCode::CONFLICT
        }
        ServiceError::AccountLocked => StatusCode::LOCKED,
        ServiceError::InsufficientFunds
        | ServiceError::ExceedsTransferLimit
        | ServiceError::ExceedsDailyLimit
        | ServiceError::SelfTransfer
        | ServiceError::InvalidPin
        | ServiceError::InvalidPinFormat(_)
        | ServiceError::InvalidName
        | ServiceError::Command(_) => StatusCode::BAD_REQUEST,
        ServiceError::Database(_) | ServiceError::Security(_) | ServiceError::Internal(_) => {
            StatusCode::INTERNAL_SERVER_ERROR
        }
    };
    api_error(status, e.to_string())
}
