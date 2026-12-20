use async_trait::async_trait;
use reqwest::Client;

use super::{GatewayError, SmsGateway};
use crate::config::Config;
use crate::domain::Phone;

/// Live SMS delivery via the Twilio REST API.
pub struct TwilioGateway {
    client: Client,
    account_sid: String,
    auth_token: String,
    from: String,
}

impl TwilioGateway {
    pub fn from_config(config: &Config) -> Result<Self, GatewayError> {
        let account_sid = config
            .twilio_account_sid
            .clone()
            .ok_or_else(|| GatewayError::NotConfigured("TWILIO_ACCOUNT_SID is missing".into()))?;
        let auth_token = config
            .twilio_auth_token
            .clone()
            .ok_or_else(|| GatewayError::NotConfigured("TWILIO_AUTH_TOKEN is missing".into()))?;
        let from = config
            .twilio_from
            .clone()
            .ok_or_else(|| GatewayError::NotConfigured("TWILIO_FROM is missing".into()))?;
        Ok(Self {
            client: Client::new(),
            account_sid,
            auth_token,
            from,
        })
    }
}

#[async_trait]
impl SmsGateway for TwilioGateway {
    async fn send(&self, to: &Phone, message: &str) -> Result<(), GatewayError> {
        let url = format!(
            "https://api.twilio.com/2010-04-01/Accounts/{}/Messages.json",
            self.account_sid
        );
        let resp = self
            .client
            .post(&url)
            .basic_auth(&self.account_sid, Some(&self.auth_token))
            .form(&[
                ("To", to.as_str()),
                ("From", self.from.as_str()),
                ("Body", message),
            ])
            .send()
            .await
            .map_err(|e| GatewayError::Request(e.to_string()))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(GatewayError::Request(format!(
                "Twilio returned {status}: {body}"
            )));
        }
        Ok(())
    }

    fn name(&self) -> &'static str {
        "twilio"
    }
}
