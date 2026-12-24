//! Structured, actionable error types for Zenko ZData (zero panics, clear remediation hints).

use thiserror::Error;

pub type ZDataResult<T> = std::result::Result<T, ZDataError>;

#[derive(Debug, Error)]
pub enum ZDataError {
    #[error("invalid argument: {message}. Hint: {hint}")]
    InvalidArg { message: String, hint: String },

    #[error("data format error: {message}")]
    Format { message: String },

    #[error("dataset bound exceeded: {message}")]
    LimitExceeded { message: String },

    #[error("SQL error: {message}")]
    Sql { message: String },

    #[error("column not found: `{column}` (available: {available})")]
    ColumnNotFound { column: String, available: String },

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

impl ZDataError {
    pub fn invalid_arg(message: impl Into<String>, hint: impl Into<String>) -> Self {
        Self::InvalidArg {
            message: message.into(),
            hint: hint.into(),
        }
    }

    pub fn format(message: impl Into<String>) -> Self {
        Self::Format {
            message: message.into(),
        }
    }

    pub fn limit(message: impl Into<String>) -> Self {
        Self::LimitExceeded {
            message: message.into(),
        }
    }

    pub fn sql(message: impl Into<String>) -> Self {
        Self::Sql {
            message: message.into(),
        }
    }

    pub fn column_not_found(column: impl Into<String>, available: &[String]) -> Self {
        Self::ColumnNotFound {
            column: column.into(),
            available: available.join(", "),
        }
    }
}
