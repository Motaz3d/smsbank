use argon2::{
    password_hash::{rand_core::OsRng, PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum SecurityError {
    #[error("invalid PIN format: must be 4 to 6 digits")]
    InvalidPinFormat,
    #[error("failed to hash PIN: {0}")]
    Hash(String),
    #[error("failed to verify PIN: {0}")]
    Verify(String),
}

/// A PIN must be 4-6 ASCII digits.
pub fn validate_pin_format(pin: &str) -> Result<(), SecurityError> {
    if pin.len() < 4 || pin.len() > 6 || !pin.chars().all(|c| c.is_ascii_digit()) {
        return Err(SecurityError::InvalidPinFormat);
    }
    Ok(())
}

/// Hash a PIN with Argon2id. The plaintext PIN is never stored.
pub fn hash_pin(pin: &str) -> Result<String, SecurityError> {
    validate_pin_format(pin)?;
    let salt = SaltString::generate(&mut OsRng);
    let hash = Argon2::default()
        .hash_password(pin.as_bytes(), &salt)
        .map_err(|e| SecurityError::Hash(e.to_string()))?
        .to_string();
    Ok(hash)
}

/// Verify a plaintext PIN against a stored Argon2 hash.
pub fn verify_pin(pin: &str, hash: &str) -> Result<bool, SecurityError> {
    let parsed = PasswordHash::new(hash).map_err(|e| SecurityError::Verify(e.to_string()))?;
    Ok(Argon2::default()
        .verify_password(pin.as_bytes(), &parsed)
        .is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_format() {
        assert!(validate_pin_format("1234").is_ok());
        assert!(validate_pin_format("123456").is_ok());
        assert!(validate_pin_format("123").is_err());
        assert!(validate_pin_format("1234567").is_err());
        assert!(validate_pin_format("12ab").is_err());
    }

    #[test]
    fn hash_then_verify() {
        let hash = hash_pin("1234").unwrap();
        assert_ne!(hash, "1234");
        assert!(verify_pin("1234", &hash).unwrap());
        assert!(!verify_pin("9999", &hash).unwrap());
    }

    #[test]
    fn refuses_to_hash_invalid_pin() {
        assert!(hash_pin("abc").is_err());
    }
}
