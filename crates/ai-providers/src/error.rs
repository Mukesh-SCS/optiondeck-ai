use thiserror::Error;

pub type Result<T> = std::result::Result<T, AiError>;

#[derive(Debug, Error)]
pub enum AiError {
    #[error("provider disabled: {0}")]
    Disabled(String),
    #[error("http error: {0}")]
    Http(String),
    #[error("timeout after {0}s")]
    Timeout(u64),
    #[error("invalid response: {0}")]
    InvalidResponse(String),
    #[error("schema validation failed: {0}")]
    Schema(String),
    #[error("cancelled")]
    Cancelled,
    #[error("not configured: {0}")]
    NotConfigured(String),
}
