//! Data transfer objects shared by services and HTTP handlers.
//!
//! Inputs are intentionally explicit allowlists: unknown JSON fields are
//! rejected by the API (`deny_unknown_fields`) to prevent mass assignment.

use chrono::{DateTime, NaiveDate, Utc};
use keepsafe_domain::warranty::WarrantyStatus;
use serde::{Deserialize, Deserializer, Serialize};
use uuid::Uuid;

use crate::ports::ObjectReader;

/// Serde helper: missing field -> `None`, explicit `null` -> `Some(None)`,
/// value -> `Some(Some(value))`. Used for PATCH bodies that may clear fields.
pub fn double_option<'de, D, T>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

#[derive(Debug, Clone, Serialize)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MessageResponse {
    pub message: String,
}

// ---------------------------------------------------------------------------
// Auth
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegisterInput {
    pub email: String,
    pub password: String,
    #[serde(default)]
    pub timezone: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VerifyEmailInput {
    pub token: String,
    pub password: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LoginInput {
    pub email: String,
    pub password: String,
    /// Only for accounts with two-step verification.
    #[serde(default)]
    pub code: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ForgotPasswordInput {
    pub email: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResetPasswordInput {
    pub token: String,
    pub new_password: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangePasswordInput {
    pub current_password: String,
    pub new_password: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RevokeSessionsInput {
    #[serde(default)]
    pub session_id: Option<Uuid>,
    #[serde(default)]
    pub all: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
pub struct UserView {
    pub id: Uuid,
    pub email: String,
    pub timezone: String,
    pub email_verified_at: Option<DateTime<Utc>>,
    pub last_login_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub two_factor: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct SessionView {
    pub id: Uuid,
    pub created_at: DateTime<Utc>,
    pub last_seen_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
    pub current: bool,
}

/// Login result consumed by the HTTP layer. The raw session token is never
/// serialized into a JSON response body.
#[derive(Debug)]
pub struct LoginOutcome {
    pub user: UserView,
    pub session_token: String,
    pub expires_at: DateTime<Utc>,
}

// ---------------------------------------------------------------------------
// Items
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateItemInput {
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub purchased_on: Option<NaiveDate>,
    #[serde(default)]
    pub price: Option<String>,
    #[serde(default)]
    pub currency: Option<String>,
    #[serde(default)]
    pub merchant: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateItemInput {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default, deserialize_with = "double_option")]
    pub description: Option<Option<String>>,
    #[serde(default, deserialize_with = "double_option")]
    pub purchased_on: Option<Option<NaiveDate>>,
    #[serde(default, deserialize_with = "double_option")]
    pub price: Option<Option<String>>,
    #[serde(default)]
    pub currency: Option<String>,
    #[serde(default, deserialize_with = "double_option")]
    pub merchant: Option<Option<String>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ItemView {
    pub id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub purchased_on: Option<NaiveDate>,
    pub price: Option<String>,
    pub currency: String,
    pub merchant: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

// ---------------------------------------------------------------------------
// Documents
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateDocumentInput {
    pub title: String,
    pub category: String,
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default)]
    pub item_id: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateDocumentInput {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default, deserialize_with = "double_option")]
    pub notes: Option<Option<String>>,
    #[serde(default, deserialize_with = "double_option")]
    pub item_id: Option<Option<Uuid>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DocumentView {
    pub id: Uuid,
    pub title: String,
    pub category: String,
    pub notes: Option<String>,
    pub item_id: Option<Uuid>,
    pub item_name: Option<String>,
    pub file_id: Uuid,
    pub status: String,
    pub original_filename: Option<String>,
    pub content_type: Option<String>,
    pub size_bytes: Option<i64>,
    pub sha256_hex: Option<String>,
    pub scan_result: Option<String>,
    pub scan_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub upload_url: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LinkedWarrantyView {
    pub id: Uuid,
    pub provider: Option<String>,
    pub end_date: Option<NaiveDate>,
    pub status: WarrantyStatus,
}

#[derive(Debug, Clone, Serialize)]
pub struct DocumentDetailView {
    #[serde(flatten)]
    pub document: DocumentView,
    pub linked_warranties: Vec<LinkedWarrantyView>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DocumentStatusView {
    pub id: Uuid,
    pub status: String,
    pub scan_result: Option<String>,
    pub updated_at: DateTime<Utc>,
}

/// File-upload intent built by `documents::begin_upload`.
#[derive(Debug, Clone)]
pub struct UploadIntent {
    pub document_id: Uuid,
    pub file_id: Uuid,
    pub owner_user_id: Uuid,
    pub status: String,
    pub max_bytes: u64,
}

// ---------------------------------------------------------------------------
// Warranties
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateWarrantyInput {
    pub item_id: Uuid,
    #[serde(default)]
    pub provider: Option<String>,
    #[serde(default)]
    pub start_date: Option<NaiveDate>,
    #[serde(default)]
    pub end_date: Option<NaiveDate>,
    #[serde(default)]
    pub terms: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateWarrantyInput {
    #[serde(default, deserialize_with = "double_option")]
    pub provider: Option<Option<String>>,
    #[serde(default, deserialize_with = "double_option")]
    pub start_date: Option<Option<NaiveDate>>,
    #[serde(default, deserialize_with = "double_option")]
    pub end_date: Option<Option<NaiveDate>>,
    #[serde(default, deserialize_with = "double_option")]
    pub terms: Option<Option<String>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct WarrantyView {
    pub id: Uuid,
    pub item_id: Uuid,
    pub item_name: String,
    pub provider: Option<String>,
    pub start_date: Option<NaiveDate>,
    pub end_date: Option<NaiveDate>,
    pub terms: Option<String>,
    pub status: WarrantyStatus,
    pub days_remaining: Option<i64>,
    pub document_ids: Vec<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LinkDocumentInput {
    pub document_id: Uuid,
}

// ---------------------------------------------------------------------------
// Reminders & dashboard
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
pub struct ReminderView {
    pub id: Uuid,
    pub warranty_id: Uuid,
    pub item_id: Uuid,
    pub item_name: String,
    pub warranty_provider: Option<String>,
    pub warranty_end_date: Option<NaiveDate>,
    pub offset_days: i32,
    pub scheduled_for: NaiveDate,
    pub status: String,
    pub delivered_at: Option<DateTime<Utc>>,
    pub read_at: Option<DateTime<Utc>>,
    pub cancelled_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub warranty_status: WarrantyStatus,
}

#[derive(Debug, Clone, Serialize)]
pub struct ReminderListResponse {
    pub items: Vec<ReminderView>,
    pub unread_count: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct UpcomingWarrantyView {
    pub warranty_id: Uuid,
    pub item_id: Uuid,
    pub item_name: String,
    pub provider: Option<String>,
    pub end_date: NaiveDate,
    pub days_remaining: i64,
    pub status: WarrantyStatus,
}

#[derive(Debug, Clone, Serialize)]
pub struct DashboardView {
    pub total_items: i64,
    pub available_documents: i64,
    pub active_warranties: i64,
    pub expiring_soon_warranties: i64,
    pub expired_warranties: i64,
    pub unread_reminders: i64,
    pub storage_used_bytes: i64,
    pub storage_quota_bytes: i64,
    pub upcoming: Vec<UpcomingWarrantyView>,
}

// ---------------------------------------------------------------------------
// Privacy
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReauthInput {
    pub password: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TwoFactorCodeInput {
    pub code: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TwoFactorDisableInput {
    pub password: String,
    pub code: String,
}

#[derive(Serialize)]
pub struct TwoFactorSetupView {
    pub secret: String,
    /// `otpauth://` address for the QR code.
    pub uri: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeleteAccountInput {
    pub password: String,
    pub confirmation: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ExportRequestView {
    pub id: Uuid,
    pub status: String,
    pub size_bytes: Option<i64>,
    pub expires_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
    pub download_url: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DeleteAccountResponse {
    pub request_id: Uuid,
    pub status: String,
    pub message: String,
}

pub struct DownloadPayload {
    pub body: ObjectReader,
    pub size_bytes: u64,
    pub content_type: String,
    /// ASCII-safe fallback for the classic `filename=` parameter.
    pub filename: String,
    /// Sanitized original filename for RFC 5987 `filename*=UTF-8''...`.
    pub filename_utf8: String,
}
