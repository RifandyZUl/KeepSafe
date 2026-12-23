//! Privacy-minimized audit trail.
//!
//! Allowed: event type, resource type/ID, pseudonymous actor UUID, request ID,
//! outcome, timestamp. Never allowed: email, filenames, document content,
//! passwords, session tokens, reset tokens, object keys, or request bodies.

use sqlx::PgPool;
use uuid::Uuid;

pub async fn record(
    pool: &PgPool,
    actor_user_id: Option<Uuid>,
    event_type: &str,
    resource_type: Option<&str>,
    resource_id: Option<Uuid>,
    request_id: Option<&str>,
    outcome: &str,
) {
    let result = sqlx::query(
        "INSERT INTO audit_events (actor_user_id, event_type, resource_type, resource_id, request_id, outcome) \
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(actor_user_id)
    .bind(event_type)
    .bind(resource_type)
    .bind(resource_id)
    .bind(request_id)
    .bind(outcome)
    .execute(pool)
    .await;

    if let Err(error) = result {
        // Best-effort: an audit sink outage must be visible to operators but
        // must not leak parameters into logs.
        tracing::error!(error = %error, event_type, "failed to write audit event");
    }
}
