use serde::{Serialize, Serializer};

/// Errors returned to the UI from Tauri commands.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("Radio Browser request failed: {0}")]
    RadioBrowser(String),
    /// Without a detail when the desktop or the user said no.
    #[error("Can't change the startup setting{}", detail(.0))]
    Startup(String),
    #[error("{0}")]
    Audio(String),
    /// Exporting or importing favorites; the message is already a full sentence.
    #[error("{0}")]
    Favorites(String),
}

fn detail(text: &str) -> String {
    if text.is_empty() { String::new() } else { format!(": {text}") }
}

impl Serialize for AppError {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

pub type AppResult<T> = Result<T, AppError>;
