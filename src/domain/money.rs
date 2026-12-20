use serde::{Deserialize, Serialize};
use std::fmt;
use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum MoneyError {
    #[error("invalid amount: {0}")]
    Invalid(String),
    #[error("amount must be greater than zero")]
    NonPositive,
    #[error("amount is too large")]
    TooLarge,
}

/// A positive monetary amount stored as integer minor units (cents).
///
/// Using integers avoids the rounding errors that make floating point
/// unsuitable for money.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Money(i64);

impl Money {
    pub fn from_cents(cents: i64) -> Result<Self, MoneyError> {
        if cents <= 0 {
            return Err(MoneyError::NonPositive);
        }
        Ok(Money(cents))
    }

    /// Parse a human amount such as `"2500"` or `"2500.50"` into cents.
    pub fn parse(input: &str) -> Result<Self, MoneyError> {
        let s = input.trim();
        if s.is_empty() {
            return Err(MoneyError::Invalid(input.to_string()));
        }

        let mut parts = s.split('.');
        let whole = parts.next().unwrap_or("");
        let frac = parts.next();
        if parts.next().is_some() {
            return Err(MoneyError::Invalid(input.to_string()));
        }
        if whole.is_empty() || !whole.chars().all(|c| c.is_ascii_digit()) {
            return Err(MoneyError::Invalid(input.to_string()));
        }
        let frac = frac.unwrap_or("");
        if frac.len() > 2 || !frac.chars().all(|c| c.is_ascii_digit()) {
            return Err(MoneyError::Invalid(input.to_string()));
        }

        let whole_val: i64 = whole.parse().map_err(|_| MoneyError::TooLarge)?;
        let frac_val: i64 = match frac.len() {
            0 => 0,
            1 => {
                frac.parse::<i64>()
                    .map_err(|_| MoneyError::Invalid(input.to_string()))?
                    * 10
            }
            2 => frac
                .parse::<i64>()
                .map_err(|_| MoneyError::Invalid(input.to_string()))?,
            _ => unreachable!(),
        };

        let cents = whole_val
            .checked_mul(100)
            .and_then(|v| v.checked_add(frac_val))
            .ok_or(MoneyError::TooLarge)?;
        if cents <= 0 {
            return Err(MoneyError::NonPositive);
        }
        Ok(Money(cents))
    }

    pub fn cents(self) -> i64 {
        self.0
    }
}

impl fmt::Display for Money {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", format_cents(self.0))
    }
}

/// Format an integer number of cents as a decimal string, e.g. `250050` -> `2500.50`.
pub fn format_cents(cents: i64) -> String {
    let sign = if cents < 0 { "-" } else { "" };
    let abs = cents.abs();
    format!("{}{}.{:02}", sign, abs / 100, abs % 100)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_whole_and_decimal_amounts() {
        assert_eq!(Money::parse("2500").unwrap().cents(), 250_000);
        assert_eq!(Money::parse("2500.5").unwrap().cents(), 250_050);
        assert_eq!(Money::parse("2500.50").unwrap().cents(), 250_050);
        assert_eq!(Money::parse("0.50").unwrap().cents(), 50);
    }

    #[test]
    fn rejects_bad_amounts() {
        assert!(Money::parse("").is_err());
        assert!(Money::parse("0").is_err());
        assert!(Money::parse("-5").is_err());
        assert!(Money::parse("12.345").is_err());
        assert!(Money::parse("abc").is_err());
        assert!(Money::parse("1,000").is_err());
    }

    #[test]
    fn formats_cents() {
        assert_eq!(format_cents(250_000), "2500.00");
        assert_eq!(format_cents(250_050), "2500.50");
        assert_eq!(format_cents(5), "0.05");
    }
}
