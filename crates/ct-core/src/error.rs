use serde::Serialize;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum AppError {
    #[error("validation error: {0}")]
    Validation(String),
    #[error("failed to spawn PTY: {0}")]
    PtySpawn(String),
    #[error("PTY session not found: {0}")]
    PtyNotFound(String),
    #[error("PTY I/O error: {0}")]
    PtyIo(String),
    #[error("config error: {0}")]
    Config(String),
}

#[derive(Serialize)]
struct SerializedError<'a> {
    code: &'a str,
    message: String,
}

impl AppError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Validation(_) => "VALIDATION_ERROR",
            Self::PtySpawn(_) => "PTY_SPAWN_ERROR",
            Self::PtyNotFound(_) => "PTY_NOT_FOUND",
            Self::PtyIo(_) => "PTY_IO_ERROR",
            Self::Config(_) => "CONFIG_ERROR",
        }
    }
}

impl Serialize for AppError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        let payload = SerializedError {
            code: self.code(),
            message: self.to_string(),
        };
        payload.serialize(serializer)
    }
}
