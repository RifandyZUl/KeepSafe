//! End-to-end integration tests against a real PostgreSQL instance, local
//! private storage, the built-in fail-closed scanner, and the file mail sink.
//!
//! Set `TEST_DATABASE_URL` to run them, for example:
//! `postgres://keepsafe:keepsafe@127.0.0.1:55432/keepsafe` (port bebas).
//! Without it the tests report that they were skipped.

mod common;

mod audit_regressions;
mod bearer;
mod breached_passwords;
mod failure_modes;
mod journey;
mod private_use;
mod rate_limiting;
mod retention;
mod schema_upgrade;
