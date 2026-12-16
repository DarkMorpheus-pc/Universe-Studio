use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Unified serializable error payload returned across all Tauri IPC boundaries.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StudioErrorPayload {
    pub code: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<String>,
}

/// Canonical error enum for Universe Motion Studio backend crates.
#[derive(Debug, Error)]
pub enum StudioError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Invalid path '{path}': {reason}")]
    InvalidPath { path: String, reason: String },

    #[error("Not found: {0}")]
    NotFound(String),

    #[error("Configuration error: {0}")]
    Config(String),

    #[error("Serialization error: {0}")]
    Serialization(String),

    #[error("Git error: {0}")]
    Git(String),

    #[error("PTY error: {0}")]
    Pty(String),

    #[error("LSP error: {0}")]
    Lsp(String),

    #[error("Designer schema error: {0}")]
    Designer(String),

    #[error("BlazeAI error: {0}")]
    BlazeAi(String),

    #[error("Process execution failed: {0}")]
    Process(String),
}

impl StudioError {
    /// Returns a stable machine-readable error code for IPC callers.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Io(_) => "E_IO",
            Self::InvalidPath { .. } => "E_INVALID_PATH",
            Self::NotFound(_) => "E_NOT_FOUND",
            Self::Config(_) => "E_CONFIG",
            Self::Serialization(_) => "E_SERIALIZATION",
            Self::Git(_) => "E_GIT",
            Self::Pty(_) => "E_PTY",
            Self::Lsp(_) => "E_LSP",
            Self::Designer(_) => "E_DESIGNER",
            Self::BlazeAi(_) => "E_BLAZEAI",
            Self::Process(_) => "E_PROCESS",
        }
    }

    /// Converts this error into an IPC-friendly structured payload.
    pub fn to_payload(&self) -> StudioErrorPayload {
        StudioErrorPayload {
            code: self.code().to_string(),
            message: self.to_string(),
            details: None,
        }
    }
}

impl Serialize for StudioError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        self.to_payload().serialize(serializer)
    }
}

pub type StudioResult<T> = Result<T, StudioError>;
