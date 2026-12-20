use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;
use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum PhoneError {
    #[error("invalid phone number: {0}")]
    Invalid(String),
}

/// A normalised phone number in E.164-like form (always starts with `+`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Phone(String);

impl Phone {
    /// Parse and normalise a phone number.
    ///
    /// Accepts:
    /// - `+250700000001` (already international)
    /// - `0700000001` (local trunk form, uses `default_cc` such as `+250`)
    /// - `250700000001` (digits only, treated as international)
    pub fn parse(input: &str, default_cc: &str) -> Result<Self, PhoneError> {
        let cleaned: String = input
            .chars()
            .filter(|c| c.is_ascii_digit() || *c == '+')
            .collect();
        if cleaned.is_empty() {
            return Err(PhoneError::Invalid(input.to_string()));
        }

        let digits = if let Some(rest) = cleaned.strip_prefix('+') {
            rest.to_string()
        } else if let Some(rest) = cleaned.strip_prefix('0') {
            let cc = default_cc.trim_start_matches('+');
            format!("{}{}", cc, rest)
        } else {
            cleaned
        };

        if digits.len() < 8 || digits.len() > 15 || !digits.chars().all(|c| c.is_ascii_digit()) {
            return Err(PhoneError::Invalid(input.to_string()));
        }
        Ok(Phone(format!("+{}", digits)))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Build a phone from an already-normalised E.164 string (crate-internal).
    pub(crate) fn from_normalized(s: &str) -> Self {
        Phone(s.to_string())
    }
}

impl fmt::Display for Phone {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for Phone {
    type Err = PhoneError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Phone::parse(s, "+250")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalises_international() {
        assert_eq!(
            Phone::parse("+250700000001", "+250").unwrap().as_str(),
            "+250700000001"
        );
    }

    #[test]
    fn normalises_local_with_country_code() {
        assert_eq!(
            Phone::parse("0700000001", "+250").unwrap().as_str(),
            "+250700000001"
        );
    }

    #[test]
    fn strips_spaces_and_dashes() {
        assert_eq!(
            Phone::parse("+250 700-000-001", "+250").unwrap().as_str(),
            "+250700000001"
        );
    }

    #[test]
    fn rejects_too_short() {
        assert!(Phone::parse("123", "+250").is_err());
        assert!(Phone::parse("", "+250").is_err());
    }
}
