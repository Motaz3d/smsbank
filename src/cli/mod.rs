//! Command-line interface: server, database setup, demo seeding and the
//! zero-dependency SMS simulator.

use std::io::{self, Write};
use std::sync::Arc;

use clap::{Parser, Subcommand};
use uuid::Uuid;

use crate::config::Config;
use crate::db;
use crate::domain::{Money, Phone};
use crate::gateway::{build_gateway, MockGateway, SmsGateway};
use crate::handlers::{build_router, AppState};
use crate::service::{BankingService, ServiceError};

#[derive(Parser)]
#[command(
    name = "smsbank",
    version,
    about = "SMS Bank — a core banking engine (Rust)"
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Commands>,
}

#[derive(Subcommand)]
pub enum Commands {
    /// Start the HTTP server (SMS webhook + REST API).
    Serve,
    /// Initialise the database (run migrations).
    Init,
    /// Create demo accounts with initial balances.
    Seed,
    /// Simulate a single inbound SMS and print the reply.
    Simulate {
        /// Sender phone number.
        #[arg(long)]
        from: String,
        /// SMS body, e.g. "BAL 1234".
        #[arg(long)]
        text: String,
        /// Optional message id (reuse the same id twice to test idempotency).
        #[arg(long)]
        id: Option<String>,
    },
    /// Interactive SMS simulator.
    Repl {
        /// Default sender phone number.
        #[arg(long)]
        from: Option<String>,
    },
}

pub async fn run(cli: Cli, config: Config) -> Result<(), Box<dyn std::error::Error>> {
    let command = cli.command.unwrap_or(Commands::Serve);
    match command {
        Commands::Serve => serve(config).await,
        Commands::Init => {
            let _pool = db::connect_and_migrate(&config.database_url).await?;
            println!("Database initialised at {}", config.database_url);
            Ok(())
        }
        Commands::Seed => seed(config).await,
        Commands::Simulate { from, text, id } => simulate(config, &from, &text, id).await,
        Commands::Repl { from } => repl(config, from).await,
    }
}

async fn serve(config: Config) -> Result<(), Box<dyn std::error::Error>> {
    let pool = db::connect_and_migrate(&config.database_url).await?;
    let gateway: Arc<dyn SmsGateway> = Arc::from(build_gateway(&config)?);
    let service = Arc::new(BankingService::with_gateway(
        pool,
        Arc::new(config.clone()),
        gateway.clone(),
    ));
    let state = AppState { service, gateway };

    let router = build_router(state);
    let listener = tokio::net::TcpListener::bind(&config.bind_addr).await?;
    tracing::info!("SMS Bank listening on http://{}", config.bind_addr);
    axum::serve(listener, router).await?;
    Ok(())
}

async fn seed(config: Config) -> Result<(), Box<dyn std::error::Error>> {
    let pool = db::connect_and_migrate(&config.database_url).await?;
    let service = BankingService::new(pool, Arc::new(config.clone()));
    let cc = config.default_country_code.clone();

    let demo = [
        ("+250700000001", "Alice Demo", "1234", "5000"),
        ("+250700000002", "Bob Demo", "1234", "3000"),
    ];

    for (phone_str, name, pin, amount) in demo {
        let phone = Phone::parse(phone_str, &cc)?;
        match service.register(&phone, name, pin).await {
            Ok(_) => {}
            Err(ServiceError::AccountAlreadyExists) => {}
            Err(e) => return Err(e.into()),
        }

        let acct = service.get_account(&phone).await?;
        if acct.balance_cents == 0 {
            let amount = Money::parse(amount)?;
            let reference = format!("seed-{}", Uuid::new_v4());
            service.deposit(&phone, amount, &reference).await?;
        }
        println!("Seeded {name} <{phone_str}> PIN {pin}");
    }

    println!("Done. Try:\n  cargo run -- simulate --from +250700000001 --text \"BAL 1234\"");
    Ok(())
}

async fn simulate(
    config: Config,
    from: &str,
    text: &str,
    id: Option<String>,
) -> Result<(), Box<dyn std::error::Error>> {
    let pool = db::connect_and_migrate(&config.database_url).await?;
    let gateway = Arc::new(MockGateway::default());
    let gateway_dyn: Arc<dyn SmsGateway> = gateway.clone();
    let service = BankingService::with_gateway(pool, Arc::new(config.clone()), gateway_dyn);

    let phone = Phone::parse(from, &config.default_country_code)?;
    let external_id = id.unwrap_or_else(|| Uuid::new_v4().to_string());
    let reply = service.handle_inbound(&phone, text, &external_id).await;
    println!("{reply}");

    // Show any messages the gateway delivered separately (e.g. OTP codes).
    for (to, message) in gateway.sent_messages() {
        println!("(SMS to {to}): {message}");
    }
    Ok(())
}

async fn repl(
    config: Config,
    default_from: Option<String>,
) -> Result<(), Box<dyn std::error::Error>> {
    let pool = db::connect_and_migrate(&config.database_url).await?;
    let gateway = Arc::new(MockGateway::default());
    let gateway_dyn: Arc<dyn SmsGateway> = gateway.clone();
    let service = BankingService::with_gateway(pool, Arc::new(config.clone()), gateway_dyn);

    let from = match default_from {
        Some(f) => f,
        None => {
            print!("From phone (e.g. +250700000001): ");
            io::stdout().flush()?;
            let mut line = String::new();
            io::stdin().read_line(&mut line)?;
            line.trim().to_string()
        }
    };
    if from.is_empty() {
        return Ok(());
    }
    let mut phone = Phone::parse(&from, &config.default_country_code)?;

    println!(
        "Interactive SMS simulator.\n\
         Type a command (e.g. `BAL 1234`), `/from <phone>` to switch sender, or `quit`."
    );

    let mut seen_outbound = 0usize;
    loop {
        print!("[{}] > ", phone);
        io::stdout().flush()?;
        let mut line = String::new();
        let n = io::stdin().read_line(&mut line)?;
        if n == 0 {
            break;
        }
        let text = line.trim();
        if text.is_empty() {
            continue;
        }
        if text.eq_ignore_ascii_case("quit") || text.eq_ignore_ascii_case("exit") {
            break;
        }
        if let Some(rest) = text.strip_prefix("/from ") {
            match Phone::parse(rest.trim(), &config.default_country_code) {
                Ok(p) => {
                    phone = p;
                    println!("Sender set to {phone}");
                }
                Err(e) => println!("Invalid phone: {e}"),
            }
            continue;
        }
        let external_id = Uuid::new_v4().to_string();
        let reply = service.handle_inbound(&phone, text, &external_id).await;
        println!("{reply}");

        let sent = gateway.sent_messages();
        for (to, message) in sent.iter().skip(seen_outbound) {
            println!("(SMS to {to}): {message}");
        }
        seen_outbound = sent.len();
    }
    Ok(())
}
