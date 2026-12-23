//! Infrastructure adapters for KeepSafe.
//!
//! Concrete implementations of the application ports: PostgreSQL, private
//! object storage (local/S3), Argon2id hashing, rate limiting, malware
//! scanning, transactional email, and tracing.

pub mod breach;
pub mod db;
pub mod mail;
pub mod observability;
pub mod rate_limit;
pub mod scanner;
pub mod security;
pub mod settings;
pub mod storage;
