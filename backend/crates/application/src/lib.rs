//! KeepSafe use cases and ports.
//!
//! The application layer orchestrates transactions and external ports. HTTP
//! parsing, cookies, status codes, and process lifecycle belong to `apps/api`
//! and `apps/worker`.

pub mod audit;
pub mod auth;
pub mod context;
pub mod dashboard;
pub mod documents;
pub mod dto;
pub mod error;
pub mod items;
pub mod ports;
pub mod privacy;
pub mod reminders;
pub mod two_factor;
pub mod util;
pub mod warranties;
pub mod worker;

pub use context::{AppConfig, Services};
pub use error::{AppError, ErrorKind};
