//! Application-level errors mapped to the public API error envelope by `apps/api`.

use keepsafe_domain::ValidationIssue;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    BadRequest,
    Unauthorized,
    Forbidden,
    NotFound,
    Conflict,
    Gone,
    PayloadTooLarge,
    UnsupportedMediaType,
    Validation,
    TooManyRequests,
    Internal,
    ServiceUnavailable,
}

impl ErrorKind {
    pub fn status_code(self) -> u16 {
        match self {
            Self::BadRequest => 400,
            Self::Unauthorized => 401,
            Self::Forbidden => 403,
            Self::NotFound => 404,
            Self::Conflict => 409,
            Self::Gone => 410,
            Self::PayloadTooLarge => 413,
            Self::UnsupportedMediaType => 415,
            Self::Validation => 422,
            Self::TooManyRequests => 429,
            Self::Internal => 500,
            Self::ServiceUnavailable => 503,
        }
    }
}

/// A safe, client-presentable error. Never put SQL, tokens, object keys, or
/// document content in `message`.
#[derive(Debug)]
pub struct AppError {
    pub kind: ErrorKind,
    pub code: &'static str,
    pub message: String,
    pub fields: Vec<ValidationIssue>,
    pub retry_after_secs: Option<u64>,
}

impl AppError {
    pub fn new(kind: ErrorKind, code: &'static str, message: impl Into<String>) -> Self {
        Self {
            kind,
            code,
            message: message.into(),
            fields: Vec::new(),
            retry_after_secs: None,
        }
    }

    pub fn bad_request(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::BadRequest, "bad_request", message)
    }

    pub fn unauthorized() -> Self {
        Self::new(
            ErrorKind::Unauthorized,
            "unauthorized",
            "Sesi tidak valid atau telah berakhir. Silakan masuk kembali.",
        )
    }

    pub fn invalid_credentials() -> Self {
        Self::new(
            ErrorKind::Unauthorized,
            "invalid_credentials",
            "Email atau kata sandi tidak valid.",
        )
    }

    pub fn forbidden(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Forbidden, "forbidden", message)
    }

    pub fn not_found() -> Self {
        Self::new(
            ErrorKind::NotFound,
            "not_found",
            "Sumber daya tidak ditemukan.",
        )
    }

    pub fn conflict(code: &'static str, message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Conflict, code, message)
    }

    pub fn gone(code: &'static str, message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Gone, code, message)
    }

    pub fn validation(fields: Vec<ValidationIssue>) -> Self {
        Self {
            kind: ErrorKind::Validation,
            code: "validation_error",
            message: "Periksa kembali data yang Anda masukkan.".to_string(),
            fields,
            retry_after_secs: None,
        }
    }

    pub fn validation_one(field: &'static str, message: impl Into<String>) -> Self {
        Self::validation(vec![ValidationIssue::new(field, message)])
    }

    pub fn invalid_token() -> Self {
        Self::new(
            ErrorKind::BadRequest,
            "invalid_token",
            "Tautan tidak valid atau sudah kedaluwarsa.",
        )
    }

    pub fn too_many(retry_after_secs: u64) -> Self {
        let mut error = Self::new(
            ErrorKind::TooManyRequests,
            "rate_limited",
            "Terlalu banyak percobaan. Coba lagi beberapa saat lagi.",
        );
        error.retry_after_secs = Some(retry_after_secs.max(1));
        error
    }

    pub fn payload_too_large(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::PayloadTooLarge, "payload_too_large", message)
    }

    pub fn unsupported_media_type(message: impl Into<String>) -> Self {
        Self::new(
            ErrorKind::UnsupportedMediaType,
            "unsupported_media_type",
            message,
        )
    }

    pub fn unavailable(message: impl Into<String>) -> Self {
        Self::new(
            ErrorKind::ServiceUnavailable,
            "service_unavailable",
            message,
        )
    }

    pub fn internal(context: &'static str, error: impl std::fmt::Display) -> Self {
        tracing::error!(error = %error, context, "internal application error");
        Self::new(
            ErrorKind::Internal,
            "internal_error",
            "Terjadi kendala di server. Coba lagi beberapa saat lagi.",
        )
    }
}

impl From<sqlx::Error> for AppError {
    fn from(error: sqlx::Error) -> Self {
        Self::internal("database", error)
    }
}

impl std::fmt::Display for AppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for AppError {}
