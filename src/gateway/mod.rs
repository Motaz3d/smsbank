//! Outbound SMS providers behind a single trait.
//!
//! The default [`MockGateway`] needs no external account or hardware. The live
//! providers (Twilio, Africa's Talking) are compiled only when the `live`
//! feature is enabled.

use async_trait::async_trait;
use thiserror::Error;

use crate::config::{Config, GatewayKind};
use crate::domain::Phone;

#[cfg(feature = "live")]
pub mod africastalking;
pub mod mock;
#[cfg(feature = "live")]
pub mod twilio;

pub use mock::MockGateway;

#[derive(Debug, Error)]
pub enum GatewayError {
    #[error("gateway not configured: {0}")]
    NotConfigured(String),
    #[error("gateway request failed: {0}")]
    Request(String),
}

/// Anything that can deliver an SMS.
#[async_trait]
pub trait SmsGateway: Send + Sync {
    async fn send(&self, to: &Phone, message: &str) -> Result<(), GatewayError>;
    fn name(&self) -> &'static str;
}

/// Build the gateway selected by the configuration.
pub fn build_gateway(config: &Config) -> Result<Box<dyn SmsGateway>, GatewayError> {
    match config.gateway {
        GatewayKind::Mock => Ok(Box::new(MockGateway::default())),
        GatewayKind::Twilio => {
            #[cfg(feature = "live")]
            {
                let gw = twilio::TwilioGateway::from_config(config)?;
                Ok(Box::new(gw))
            }
            #[cfg(not(feature = "live"))]
            {
                Err(GatewayError::NotConfigured(
                    "the Twilio gateway needs the `live` feature (build with `--features live`)"
                        .into(),
                ))
            }
        }
        GatewayKind::AfricaTalking => {
            #[cfg(feature = "live")]
            {
                let gw = africastalking::AfricaTalkingGateway::from_config(config)?;
                Ok(Box::new(gw))
            }
            #[cfg(not(feature = "live"))]
            {
                Err(GatewayError::NotConfigured(
                    "the Africa's Talking gateway needs the `live` feature (build with `--features live`)"
                        .into(),
                ))
            }
        }
    }
}
