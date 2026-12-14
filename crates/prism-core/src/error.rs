use std::fmt;

/// Unified error type across PRISM crates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PrismError {
    Io(String),
    Config(String),
    Ipc(String),
    WindowsApi(String),
    Graphics(String),
    Media(String),
    Audio(String),
    InvalidArgument(String),
    Unsupported(String),
}

impl fmt::Display for PrismError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(msg) => write!(f, "I/O error: {msg}"),
            Self::Config(msg) => write!(f, "Configuration error: {msg}"),
            Self::Ipc(msg) => write!(f, "IPC error: {msg}"),
            Self::WindowsApi(msg) => write!(f, "Windows API error: {msg}"),
            Self::Graphics(msg) => write!(f, "Graphics error: {msg}"),
            Self::Media(msg) => write!(f, "Media error: {msg}"),
            Self::Audio(msg) => write!(f, "Audio error: {msg}"),
            Self::InvalidArgument(msg) => write!(f, "Invalid argument: {msg}"),
            Self::Unsupported(msg) => write!(f, "Unsupported: {msg}"),
        }
    }
}

impl std::error::Error for PrismError {}

impl From<std::io::Error> for PrismError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err.to_string())
    }
}

impl From<serde_json::Error> for PrismError {
    fn from(err: serde_json::Error) -> Self {
        Self::Config(err.to_string())
    }
}

pub type PrismResult<T> = Result<T, PrismError>;
