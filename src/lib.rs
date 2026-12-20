//! SMS Bank — a production-oriented core banking engine.
//!
//! The crate is organised in layers:
//! - [`domain`]: pure value types (money, phone, parsed SMS commands).
//! - [`security`]: PIN hashing / verification.
//! - [`db`]: connection setup and embedded migrations.
//! - [`gateway`]: outbound SMS providers (mock + optional live adapters).
//! - [`service`]: the banking business logic (the heart of the system).
//! - [`handlers`]: HTTP surface (SMS webhook + REST API).
//! - [`cli`]: command-line simulator so the project runs with zero setup.

pub mod cli;
pub mod config;
pub mod db;
pub mod domain;
pub mod error;
pub mod gateway;
pub mod handlers;
pub mod security;
pub mod service;

pub use config::Config;
