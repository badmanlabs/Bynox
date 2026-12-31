use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErrorCode {
    InvalidUrl,
    InvalidInput,
    NotFound,
    Network,
    TlsRequired,
    RangeNotSupported,
    HttpStatus(u16),
    RedirectLimit,
    StorageFull,
    Io,
    Paused,
    Parse,
    PolicyBlocked,
    Internal,
}

impl ErrorCode {
    pub fn as_str(&self) -> &'static str {
        match self {
            ErrorCode::InvalidUrl => "INVALID_URL",
            ErrorCode::InvalidInput => "INVALID_INPUT",
            ErrorCode::NotFound => "NOT_FOUND",
            ErrorCode::Network => "NETWORK",
            ErrorCode::TlsRequired => "TLS_REQUIRED",
            ErrorCode::RangeNotSupported => "RANGE_NOT_SUPPORTED",
            ErrorCode::HttpStatus(_) => "HTTP_STATUS",
            ErrorCode::RedirectLimit => "REDIRECT_LIMIT",
            ErrorCode::StorageFull => "STORAGE_FULL",
            ErrorCode::Io => "IO",
            ErrorCode::Paused => "PAUSED",
            ErrorCode::Parse => "PARSE",
            ErrorCode::PolicyBlocked => "POLICY_BLOCKED",
            ErrorCode::Internal => "INTERNAL",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BynoxError {
    pub code: ErrorCode,
    pub message: String,
}

impl BynoxError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    pub fn invalid_url(msg: impl Into<String>) -> Self {
        Self::new(ErrorCode::InvalidUrl, msg)
    }

    pub fn invalid_input(msg: impl Into<String>) -> Self {
        Self::new(ErrorCode::InvalidInput, msg)
    }

    pub fn not_found(msg: impl Into<String>) -> Self {
        Self::new(ErrorCode::NotFound, msg)
    }

    pub fn network(msg: impl Into<String>) -> Self {
        Self::new(ErrorCode::Network, msg)
    }

    pub fn parse(msg: impl Into<String>) -> Self {
        Self::new(ErrorCode::Parse, msg)
    }

    pub fn io(msg: impl Into<String>) -> Self {
        Self::new(ErrorCode::Io, msg)
    }
}

impl fmt::Display for BynoxError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.code {
            ErrorCode::HttpStatus(status) => {
                write!(f, "{} ({}): {}", self.code.as_str(), status, self.message)
            }
            _ => write!(f, "{}: {}", self.code.as_str(), self.message),
        }
    }
}

impl std::error::Error for BynoxError {}

impl From<std::io::Error> for BynoxError {
    fn from(err: std::io::Error) -> Self {
        BynoxError::new(ErrorCode::Io, err.to_string())
    }
}

pub type Result<T> = std::result::Result<T, BynoxError>;
