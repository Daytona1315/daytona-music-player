use serde::{Deserialize, Serialize};
use specta::Type;
use thiserror::Error;

/// Unified, serializable application error returned across IPC boundaries.
#[derive(Debug, Clone, PartialEq, Eq, Error, Serialize, Deserialize, Type)]
#[serde(tag = "code", rename_all = "snake_case")]
pub enum AppError {
    #[error("Invalid hex color value: {value}")]
    InvalidColor { value: String },

    #[error("Settings persistence failed: {message}")]
    SettingsIo { message: String },

    #[error("Window operation failed: {message}")]
    Window { message: String },

    #[error("Library error: {message}")]
    Library { message: String },

    #[error("Audio engine error: {message}")]
    Audio { message: String },

    #[error("Resource not found: {message}")]
    NotFound { message: String },

    #[error("Internal state error: {message}")]
    Internal { message: String },
}

/// Convenience result alias for application operations.
pub type AppResult<T> = Result<T, AppError>;
