use serde::{Serialize, Serializer};

/// Errors returned to the UI from Tauri commands.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("Radio Browser request failed: {0}")]
    RadioBrowser(String),
    #[error("{0}")]
    Audio(String),
}

impl Serialize for AppError {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

pub type AppResult<T> = Result<T, AppError>;
