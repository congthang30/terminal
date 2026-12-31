use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ContextErrorCode {
    Unbound,
    Denied,
    NotFound,
    Gone,
    ConsentRequired,
    SecretBlocked,
    Invalid,
    TooLarge,
    Quota,
    Busy,
    UnknownOutcome,
    Conflict,
    PossibleDuplicate,
    StaleCursor,
    StaleVersion,
    Incompatible,
}

impl ContextErrorCode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unbound => "UNBOUND",
            Self::Denied => "DENIED",
            Self::NotFound => "NOT_FOUND",
            Self::Gone => "GONE",
            Self::ConsentRequired => "CONSENT_REQUIRED",
            Self::SecretBlocked => "SECRET_BLOCKED",
            Self::Invalid => "INVALID",
            Self::TooLarge => "TOO_LARGE",
            Self::Quota => "QUOTA",
            Self::Busy => "BUSY",
            Self::UnknownOutcome => "UNKNOWN_OUTCOME",
            Self::Conflict => "CONFLICT",
            Self::PossibleDuplicate => "POSSIBLE_DUPLICATE",
            Self::StaleCursor => "STALE_CURSOR",
            Self::StaleVersion => "STALE_VERSION",
            Self::Incompatible => "INCOMPATIBLE",
        }
    }

    pub fn is_retryable(self) -> bool {
        matches!(self, Self::Busy)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireContextError {
    pub code: ContextErrorCode,
    pub retryable: bool,
}

#[derive(Debug, Error)]
#[error("context error [{code}]: {message}", code = self.code.as_str())]
pub struct ContextError {
    pub code: ContextErrorCode,
    pub retryable: bool,
    pub message: String,
}

impl ContextError {
    pub fn new(code: ContextErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            retryable: code.is_retryable(),
            message: message.into(),
        }
    }

    pub fn invalid(message: impl Into<String>) -> Self {
        Self::new(ContextErrorCode::Invalid, message)
    }

    pub fn denied(message: impl Into<String>) -> Self {
        Self::new(ContextErrorCode::Denied, message)
    }

    pub fn unbound(message: impl Into<String>) -> Self {
        Self::new(ContextErrorCode::Unbound, message)
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(ContextErrorCode::NotFound, message)
    }

    pub fn gone(message: impl Into<String>) -> Self {
        Self::new(ContextErrorCode::Gone, message)
    }

    pub fn busy(message: impl Into<String>) -> Self {
        Self::new(ContextErrorCode::Busy, message)
    }

    pub fn quota(message: impl Into<String>) -> Self {
        Self::new(ContextErrorCode::Quota, message)
    }

    pub fn conflict(message: impl Into<String>) -> Self {
        Self::new(ContextErrorCode::Conflict, message)
    }

    pub fn stale_version(message: impl Into<String>) -> Self {
        Self::new(ContextErrorCode::StaleVersion, message)
    }

    pub fn stale_cursor(message: impl Into<String>) -> Self {
        Self::new(ContextErrorCode::StaleCursor, message)
    }

    pub fn secret_blocked(message: impl Into<String>) -> Self {
        Self::new(ContextErrorCode::SecretBlocked, message)
    }

    pub fn too_large(message: impl Into<String>) -> Self {
        Self::new(ContextErrorCode::TooLarge, message)
    }

    pub fn incompatible(message: impl Into<String>) -> Self {
        Self::new(ContextErrorCode::Incompatible, message)
    }

    pub fn consent_required(message: impl Into<String>) -> Self {
        Self::new(ContextErrorCode::ConsentRequired, message)
    }

    pub fn possible_duplicate(message: impl Into<String>) -> Self {
        Self::new(ContextErrorCode::PossibleDuplicate, message)
    }

    pub fn unknown_outcome(message: impl Into<String>) -> Self {
        Self::new(ContextErrorCode::UnknownOutcome, message)
    }

    pub fn to_wire(&self) -> WireContextError {
        WireContextError {
            code: self.code,
            retryable: self.retryable,
        }
    }
}

pub fn map_sqlite_error(err: rusqlite::Error) -> ContextError {
    match &err {
        rusqlite::Error::SqliteFailure(code, _) => map_sqlite_failure_code(code.code),
        _ => ContextError::invalid("database operation failed"),
    }
}

fn map_sqlite_failure_code(code: rusqlite::ErrorCode) -> ContextError {
    match code {
        rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked => {
            ContextError::busy("database busy")
        }
        rusqlite::ErrorCode::DiskFull => ContextError::quota("storage full"),
        rusqlite::ErrorCode::DatabaseCorrupt | rusqlite::ErrorCode::NotADatabase => {
            ContextError::incompatible("database corrupted")
        }
        rusqlite::ErrorCode::ReadOnly | rusqlite::ErrorCode::PermissionDenied => {
            ContextError::denied("storage permission denied")
        }
        rusqlite::ErrorCode::ConstraintViolation => {
            ContextError::conflict("database constraint violation")
        }
        _ => ContextError::invalid("database error"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wire_error_serializes_exact_contract_codes() {
        let err = ContextError::busy("lock timeout");
        assert!(err.retryable);
        let json = serde_json::to_value(err.to_wire()).ok();
        assert_eq!(
            json,
            Some(serde_json::json!({"code": "BUSY", "retryable": true}))
        );
        let denied = ContextError::denied("scope mismatch");
        assert!(!denied.retryable);
        assert_eq!(denied.code.as_str(), "DENIED");
    }
}
