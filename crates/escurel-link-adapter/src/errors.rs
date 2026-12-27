use thiserror::Error;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum AdapterError {
    #[error("unauthorized: {0}")]
    Unauthorized(String),
    #[error("forbidden: {0}")]
    Forbidden(String),
    #[error("invalid request: {0}")]
    InvalidRequest(String),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("event id conflict (409 EVENT_ID_CONFLICT): {0}")]
    EventIdConflict(String),
    #[error("part conflict (409 PART_CONFLICT): {0}")]
    PartConflict(String),
    #[error("payload too large: {0}")]
    PayloadTooLarge(String),
    #[error("resource exhausted: {0}")]
    ResourceExhausted(String),
    #[error("revocation sync barrier failed (fail closed): {0}")]
    RevocationSyncFailed(String),
    #[error("receipt/signature error: {0}")]
    CryptoError(String),
    #[error("storage error: {0}")]
    StorageError(String),
    #[error("upstream error: {0}")]
    UpstreamError(String),
}

impl AdapterError {
    pub const fn http_status(&self) -> u16 {
        match self {
            Self::Unauthorized(_) => 401,
            Self::Forbidden(_) => 403,
            Self::InvalidRequest(_) | Self::CryptoError(_) => 400,
            Self::NotFound(_) => 404,
            Self::EventIdConflict(_) | Self::PartConflict(_) => 409,
            Self::PayloadTooLarge(_) => 413,
            Self::ResourceExhausted(_) => 429,
            Self::RevocationSyncFailed(_) | Self::UpstreamError(_) => 503,
            Self::StorageError(_) => 500,
        }
    }

    pub const fn error_code(&self) -> &'static str {
        match self {
            Self::Unauthorized(_) => "ESC-UNAUTHORIZED",
            Self::Forbidden(_) => "ESC-FORBIDDEN",
            Self::InvalidRequest(_) => "ESC-INVALID-REQUEST",
            Self::NotFound(_) => "ESC-NOT-FOUND",
            Self::EventIdConflict(_) => "EVENT_ID_CONFLICT",
            Self::PartConflict(_) => "PART_CONFLICT",
            Self::PayloadTooLarge(_) => "ESC-PAYLOAD-TOO-LARGE",
            Self::ResourceExhausted(_) => "ESC-RESOURCE-EXHAUSTED",
            Self::RevocationSyncFailed(_) => "REVOCATION_SYNC_REQUIRED",
            Self::CryptoError(_) => "ESC-CRYPTO-ERROR",
            Self::StorageError(_) => "ESC-STORAGE-ERROR",
            Self::UpstreamError(_) => "ESC-UPSTREAM-ERROR",
        }
    }
}

pub type Result<T> = std::result::Result<T, AdapterError>;
