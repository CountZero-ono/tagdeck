use std::path::PathBuf;

pub type Result<T> = std::result::Result<T, TagDeckError>;

#[derive(Debug, thiserror::Error)]
pub enum TagDeckError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("SQLite error: {0}")]
    Sqlite(#[from] rusqlite::Error),

    #[error("JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("Failed to read audio metadata from {path}: {message}")]
    AudioRead { path: PathBuf, message: String },

    #[error("Failed to write audio metadata to {path}: {message}")]
    AudioWrite { path: PathBuf, message: String },

    #[error("Unsupported audio format for {path}: {detail}")]
    UnsupportedFormat { path: PathBuf, detail: String },

    #[error("Path safety violation: {0}")]
    PathSafety(String),

    #[error("Target path already exists: {target}")]
    Collision { target: PathBuf },

    #[error("Journal error: {0}")]
    Journal(String),

    #[error("Rollback failed for batch {batch_id}: {failures:?}")]
    Rollback {
        batch_id: String,
        failures: Vec<String>,
    },

    #[error("Invalid configuration: {0}")]
    InvalidConfig(String),

    #[error("Network request failed: {0}")]
    Network(String),

    #[error("External tool error: {0}")]
    ExternalTool(String),
}
