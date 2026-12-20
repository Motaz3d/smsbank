use super::money::{Money, MoneyError};
use super::phone::{Phone, PhoneError};
use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum CommandError {
    #[error("empty message")]
    Empty,
    #[error("unknown command: {0}")]
    Unknown(String),
    #[error("invalid arguments for {command}: {reason}")]
    BadArgs { command: String, reason: String },
    #[error(transparent)]
    Money(#[from] MoneyError),
    #[error(transparent)]
    Phone(#[from] PhoneError),
}

/// A parsed SMS command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// `JOIN <name> <pin>` — register a new account.
    Join { name: String, pin: String },
    /// `TRF <amount> <phone> <pin>` — transfer funds.
    Transfer {
        amount: Money,
        to: Phone,
        pin: String,
    },
    /// `CONFIRM <otp>` — confirm a large transfer that requires an OTP.
    Confirm { otp: String },
    /// `BAL <pin>` — show balance.
    Balance { pin: String },
    /// `STMT <pin>` — show recent transactions.
    Statement { pin: String },
    /// `PIN <old> <new>` — change the PIN.
    ChangePin { old_pin: String, new_pin: String },
    /// `HELP` — show the command reference.
    Help,
}

/// Parse an inbound SMS body into a [`Command`].
pub fn parse_command(input: &str, default_cc: &str) -> Result<Command, CommandError> {
    let tokens: Vec<&str> = input.split_whitespace().collect();
    if tokens.is_empty() {
        return Err(CommandError::Empty);
    }
    let verb = tokens[0].to_ascii_uppercase();
    match verb.as_str() {
        "HELP" => Ok(Command::Help),
        "JOIN" => {
            if tokens.len() < 3 {
                return Err(CommandError::BadArgs {
                    command: "JOIN".into(),
                    reason: "usage: JOIN <name> <pin>".into(),
                });
            }
            let pin = tokens[tokens.len() - 1].to_string();
            let name = tokens[1..tokens.len() - 1].join(" ");
            Ok(Command::Join { name, pin })
        }
        "TRF" => {
            if tokens.len() != 4 {
                return Err(CommandError::BadArgs {
                    command: "TRF".into(),
                    reason: "usage: TRF <amount> <phone> <pin>".into(),
                });
            }
            let amount = Money::parse(tokens[1])?;
            let to = Phone::parse(tokens[2], default_cc)?;
            let pin = tokens[3].to_string();
            Ok(Command::Transfer { amount, to, pin })
        }
        "CONFIRM" => {
            if tokens.len() != 2 {
                return Err(CommandError::BadArgs {
                    command: "CONFIRM".into(),
                    reason: "usage: CONFIRM <otp>".into(),
                });
            }
            Ok(Command::Confirm {
                otp: tokens[1].to_string(),
            })
        }
        "BAL" => {
            if tokens.len() != 2 {
                return Err(CommandError::BadArgs {
                    command: "BAL".into(),
                    reason: "usage: BAL <pin>".into(),
                });
            }
            Ok(Command::Balance {
                pin: tokens[1].to_string(),
            })
        }
        "STMT" => {
            if tokens.len() != 2 {
                return Err(CommandError::BadArgs {
                    command: "STMT".into(),
                    reason: "usage: STMT <pin>".into(),
                });
            }
            Ok(Command::Statement {
                pin: tokens[1].to_string(),
            })
        }
        "PIN" => {
            if tokens.len() != 3 {
                return Err(CommandError::BadArgs {
                    command: "PIN".into(),
                    reason: "usage: PIN <old> <new>".into(),
                });
            }
            Ok(Command::ChangePin {
                old_pin: tokens[1].to_string(),
                new_pin: tokens[2].to_string(),
            })
        }
        other => Err(CommandError::Unknown(other.to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_transfer() {
        let cmd = parse_command("trf 2500 0700000002 1234", "+250").unwrap();
        match cmd {
            Command::Transfer { amount, to, pin } => {
                assert_eq!(amount.cents(), 250_000);
                assert_eq!(to.as_str(), "+250700000002");
                assert_eq!(pin, "1234");
            }
            _ => panic!("expected transfer"),
        }
    }

    #[test]
    fn parses_join_with_spaced_name() {
        let cmd = parse_command("JOIN Motaz Omarien 1234", "+250").unwrap();
        match cmd {
            Command::Join { name, pin } => {
                assert_eq!(name, "Motaz Omarien");
                assert_eq!(pin, "1234");
            }
            _ => panic!("expected join"),
        }
    }

    #[test]
    fn parses_balance_statement_help() {
        assert_eq!(
            parse_command("BAL 1234", "+250").unwrap(),
            Command::Balance { pin: "1234".into() }
        );
        assert_eq!(
            parse_command("STMT 1234", "+250").unwrap(),
            Command::Statement { pin: "1234".into() }
        );
        assert_eq!(parse_command("help", "+250").unwrap(), Command::Help);
    }

    #[test]
    fn parses_change_pin_and_confirm() {
        assert_eq!(
            parse_command("PIN 1234 5678", "+250").unwrap(),
            Command::ChangePin {
                old_pin: "1234".into(),
                new_pin: "5678".into()
            }
        );
        assert_eq!(
            parse_command("CONFIRM 123456", "+250").unwrap(),
            Command::Confirm {
                otp: "123456".into()
            }
        );
    }

    #[test]
    fn rejects_unknown_and_bad_args() {
        assert!(matches!(
            parse_command("", "+250"),
            Err(CommandError::Empty)
        ));
        assert!(matches!(
            parse_command("FOO", "+250"),
            Err(CommandError::Unknown(_))
        ));
        assert!(matches!(
            parse_command("TRF 10", "+250"),
            Err(CommandError::BadArgs { .. })
        ));
        assert!(parse_command("TRF abc +250700000002 1234", "+250").is_err());
        assert!(matches!(
            parse_command("CONFIRM", "+250"),
            Err(CommandError::BadArgs { .. })
        ));
    }
}
