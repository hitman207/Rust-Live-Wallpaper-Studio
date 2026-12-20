//! Internal error type. Tauri commands convert this into friendly `String`s.

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("{0}")]
    Message(String),

    #[error("file system error: {0}")]
    Io(#[from] std::io::Error),

    #[error("database error: {0}")]
    Db(#[from] rusqlite::Error),
}

impl AppError {
    /// Build an error with a user-facing message.
    pub fn msg<S: Into<String>>(message: S) -> Self {
        AppError::Message(message.into())
    }
}

impl From<AppError> for String {
    fn from(error: AppError) -> String {
        error.to_string()
    }
}
