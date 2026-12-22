//! Pure business rules for KeepSafe.
//!
//! This crate has no database, HTTP, or storage dependencies. Every rule that
//! must stay identical between the API, the worker, and tests lives here.

pub mod file;
pub mod pagination;
pub mod user;
pub mod warranty;

use serde::Serialize;

/// A single user-correctable validation problem.
///
/// Messages are intentionally written in plain Indonesian so they can be shown
/// next to the matching form field without translation on the client.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ValidationIssue {
    pub field: &'static str,
    pub message: String,
}

impl ValidationIssue {
    pub fn new(field: &'static str, message: impl Into<String>) -> Self {
        Self {
            field,
            message: message.into(),
        }
    }
}
