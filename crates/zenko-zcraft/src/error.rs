//! Structured "Errors as Instructions" error model for Zenko ZCraft.
//! Every failure returns a machine-readable code, category, message, and concrete
//! recovery suggestion so both frontier LLMs and small local SLMs self-correct cleanly.

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub type ZCraftResult<T> = std::result::Result<T, ZCraftError>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCategory {
    Io,
    Format,
    Security,
    Layout,
    Validation,
    Font,
    Form,
    Argument,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ZCraftErrorReport {
    pub error_code: &'static str,
    pub category: ErrorCategory,
    pub message: String,
    pub suggestion: String,
}

#[derive(Debug, Error)]
pub enum ZCraftError {
    #[error("{message}")]
    Coded {
        code: &'static str,
        category: ErrorCategory,
        message: String,
        suggestion: String,
    },
}

impl ZCraftError {
    pub fn new(
        code: &'static str,
        category: ErrorCategory,
        message: impl Into<String>,
        suggestion: impl Into<String>,
    ) -> Self {
        Self::Coded {
            code,
            category,
            message: message.into(),
            suggestion: suggestion.into(),
        }
    }

    pub fn io(message: impl Into<String>, suggestion: impl Into<String>) -> Self {
        Self::new("ZCRAFT_IO_ERROR", ErrorCategory::Io, message, suggestion)
    }

    pub fn format(message: impl Into<String>, suggestion: impl Into<String>) -> Self {
        Self::new("ZCRAFT_FORMAT_ERROR", ErrorCategory::Format, message, suggestion)
    }

    pub fn security(message: impl Into<String>, suggestion: impl Into<String>) -> Self {
        Self::new("ZCRAFT_SECURITY_LIMIT", ErrorCategory::Security, message, suggestion)
    }

    pub fn layout(message: impl Into<String>, suggestion: impl Into<String>) -> Self {
        Self::new("ZCRAFT_LAYOUT_ERROR", ErrorCategory::Layout, message, suggestion)
    }

    pub fn font(message: impl Into<String>, suggestion: impl Into<String>) -> Self {
        Self::new("ZCRAFT_FONT_ERROR", ErrorCategory::Font, message, suggestion)
    }

    pub fn form(message: impl Into<String>, suggestion: impl Into<String>) -> Self {
        Self::new("ZCRAFT_FORM_ERROR", ErrorCategory::Form, message, suggestion)
    }

    pub fn invalid_arg(message: impl Into<String>, suggestion: impl Into<String>) -> Self {
        Self::new("ZCRAFT_INVALID_ARGUMENT", ErrorCategory::Argument, message, suggestion)
    }

    pub fn validation(message: impl Into<String>, suggestion: impl Into<String>) -> Self {
        Self::new("ZCRAFT_VALIDATION_ERROR", ErrorCategory::Validation, message, suggestion)
    }

    pub fn report(&self) -> ZCraftErrorReport {
        match self {
            Self::Coded {
                code,
                category,
                message,
                suggestion,
            } => ZCraftErrorReport {
                error_code: code,
                category: *category,
                message: message.clone(),
                suggestion: suggestion.clone(),
            },
        }
    }

    pub fn to_agent_json(&self) -> serde_json::Value {
        serde_json::to_value(self.report()).unwrap_or_else(|_| {
            serde_json::json!({
                "error_code": "ZCRAFT_INTERNAL",
                "category": "format",
                "message": self.to_string(),
                "suggestion": "Inspect input arguments and retry."
            })
        })
    }
}

impl From<std::io::Error> for ZCraftError {
    fn from(err: std::io::Error) -> Self {
        Self::io(
            format!("filesystem I/O failed: {err}"),
            "Verify the file path exists, parent directories are writable, and file permissions allow access.",
        )
    }
}
