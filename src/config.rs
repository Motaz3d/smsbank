use std::env;

/// Which SMS gateway is active.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GatewayKind {
    Mock,
    Twilio,
    AfricaTalking,
}

/// Runtime configuration, loaded from environment variables.
#[derive(Debug, Clone)]
pub struct Config {
    pub database_url: String,
    pub bind_addr: String,
    pub gateway: GatewayKind,
    pub default_country_code: String,
    pub max_transfer_cents: i64,
    pub daily_limit_cents: i64,
    pub statement_limit: i64,
    pub max_pin_attempts: i64,
    pub lock_duration_secs: i64,
    /// Transfers at or above this amount (in cents) require an OTP. 0 disables.
    pub otp_threshold_cents: i64,
    pub otp_ttl_secs: i64,
    pub otp_max_attempts: i64,
    /// Maximum inbound messages per phone per window. 0 disables.
    pub rate_limit_max: i64,
    pub rate_limit_window_secs: i64,
    pub twilio_account_sid: Option<String>,
    pub twilio_auth_token: Option<String>,
    pub twilio_from: Option<String>,
    pub at_username: Option<String>,
    pub at_api_key: Option<String>,
    pub at_from: Option<String>,
}

impl Config {
    pub fn from_env() -> Self {
        let _ = dotenvy::dotenv();
        Config {
            database_url: env::var("DATABASE_URL")
                .unwrap_or_else(|_| "sqlite://smsbank.db?mode=rwc".to_string()),
            bind_addr: env::var("BIND_ADDR").unwrap_or_else(|_| "0.0.0.0:8080".to_string()),
            gateway: match env::var("SMS_GATEWAY")
                .unwrap_or_else(|_| "mock".to_string())
                .to_ascii_lowercase()
                .as_str()
            {
                "twilio" => GatewayKind::Twilio,
                "africastalking" => GatewayKind::AfricaTalking,
                _ => GatewayKind::Mock,
            },
            default_country_code: env::var("DEFAULT_COUNTRY_CODE")
                .unwrap_or_else(|_| "+250".to_string()),
            max_transfer_cents: env_i64("MAX_TRANSFER", 5000) * 100,
            daily_limit_cents: env_i64("DAILY_LIMIT", 20000) * 100,
            statement_limit: env_i64("STATEMENT_LIMIT", 5),
            max_pin_attempts: env_i64("MAX_PIN_ATTEMPTS", 3),
            lock_duration_secs: env_i64("LOCK_DURATION_SECS", 900),
            otp_threshold_cents: env_i64("OTP_THRESHOLD", 3000) * 100,
            otp_ttl_secs: env_i64("OTP_TTL_SECS", 300),
            otp_max_attempts: env_i64("OTP_MAX_ATTEMPTS", 3),
            rate_limit_max: env_i64("RATE_LIMIT_MAX", 10),
            rate_limit_window_secs: env_i64("RATE_LIMIT_WINDOW_SECS", 60),
            twilio_account_sid: non_empty("TWILIO_ACCOUNT_SID"),
            twilio_auth_token: non_empty("TWILIO_AUTH_TOKEN"),
            twilio_from: non_empty("TWILIO_FROM"),
            at_username: non_empty("AFRICASTALKING_USERNAME"),
            at_api_key: non_empty("AFRICASTALKING_API_KEY"),
            at_from: non_empty("AFRICASTALKING_FROM"),
        }
    }
}

fn env_i64(key: &str, default: i64) -> i64 {
    env::var(key)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

fn non_empty(key: &str) -> Option<String> {
    env::var(key).ok().filter(|v| !v.is_empty())
}
