use std::sync::Mutex;

use async_trait::async_trait;

use super::{GatewayError, SmsGateway};
use crate::domain::Phone;

/// A no-op gateway that records outgoing SMS in memory and logs them.
///
/// This is the default so the project runs with zero setup: no Twilio
/// account, no GSM modem, no internet connection required.
#[derive(Default)]
pub struct MockGateway {
    sent: Mutex<Vec<(String, String)>>,
}

impl MockGateway {
    /// Return every (recipient, message) pair that was "sent".
    pub fn sent_messages(&self) -> Vec<(String, String)> {
        self.sent
            .lock()
            .expect("mock gateway lock poisoned")
            .clone()
    }
}

#[async_trait]
impl SmsGateway for MockGateway {
    async fn send(&self, to: &Phone, message: &str) -> Result<(), GatewayError> {
        tracing::info!(to = %to, message = %message, "mock SMS sent");
        self.sent
            .lock()
            .expect("mock gateway lock poisoned")
            .push((to.to_string(), message.to_string()));
        Ok(())
    }

    fn name(&self) -> &'static str {
        "mock"
    }
}
