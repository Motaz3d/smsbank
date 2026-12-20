use async_trait::async_trait;
use reqwest::Client;

use super::{GatewayError, SmsGateway};
use crate::config::Config;
use crate::domain::Phone;

/// Live SMS delivery via the Africa's Talking API.
pub struct AfricaTalkingGateway {
    client: Client,
    username: String,
    api_key: String,
    from: Option<String>,
}

impl AfricaTalkingGateway {
    pub fn from_config(config: &Config) -> Result<Self, GatewayError> {
        let username = config.at_username.clone().ok_or_else(|| {
            GatewayError::NotConfigured("AFRICASTALKING_USERNAME is missing".into())
        })?;
        let api_key = config.at_api_key.clone().ok_or_else(|| {
            GatewayError::NotConfigured("AFRICASTALKING_API_KEY is missing".into())
        })?;
        Ok(Self {
            client: Client::new(),
            username,
            api_key,
            from: config.at_from.clone(),
        })
    }
}

#[async_trait]
impl SmsGateway for AfricaTalkingGateway {
    async fn send(&self, to: &Phone, message: &str) -> Result<(), GatewayError> {
        let mut form: Vec<(&str, &str)> = vec![
            ("username", self.username.as_str()),
            ("to", to.as_str()),
            ("message", message),
        ];
        if let Some(from) = &self.from {
            form.push(("from", from.as_str()));
        }

        let resp = self
            .client
            .post("https://api.africastalking.com/version1/messaging")
            .header("apiKey", &self.api_key)
            .header("Accept", "application/json")
            .form(&form)
            .send()
            .await
            .map_err(|e| GatewayError::Request(e.to_string()))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(GatewayError::Request(format!(
                "Africa's Talking returned {status}: {body}"
            )));
        }
        Ok(())
    }

    fn name(&self) -> &'static str {
        "africastalking"
    }
}
