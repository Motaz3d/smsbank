use axum::extract::State;
use axum::Json;
use serde::{Deserialize, Serialize};

use super::AppState;
use crate::domain::Phone;

/// Inbound SMS payload. For the `mock` gateway the caller POSTs this JSON
/// directly. Live gateways would map their own webhook payload to this shape.
#[derive(Debug, Deserialize)]
pub struct InboundSmsRequest {
    /// Sender phone number.
    pub from: String,
    /// SMS body, e.g. `"BAL 1234"`.
    pub text: String,
    /// Unique gateway message id, used for idempotency.
    pub external_id: String,
}

#[derive(Debug, Serialize)]
pub struct InboundSmsResponse {
    pub reply: String,
}

/// `POST /sms/inbound` — process one inbound SMS and reply.
pub async fn inbound(
    State(state): State<AppState>,
    Json(req): Json<InboundSmsRequest>,
) -> Json<InboundSmsResponse> {
    let cc = &state.service.config().default_country_code;
    let from = match Phone::parse(&req.from, cc) {
        Ok(p) => p,
        Err(_) => {
            return Json(InboundSmsResponse {
                reply: "Invalid sender number.".to_string(),
            })
        }
    };

    let reply = state
        .service
        .handle_inbound(&from, &req.text, &req.external_id)
        .await;

    // Deliver the reply back through the configured gateway (mock just logs it).
    if let Err(e) = state.gateway.send(&from, &reply).await {
        tracing::error!(error = %e, "failed to send SMS reply");
    }

    Json(InboundSmsResponse { reply })
}
