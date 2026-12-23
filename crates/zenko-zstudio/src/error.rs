//! Structured error types with actionable hints for Zenko ZStudio.

use thiserror::Error;

pub type ZStudioResult<T> = std::result::Result<T, ZStudioError>;

#[derive(Debug, Error)]
pub enum ZStudioError {
    #[error("invalid argument: {message} (hint: {hint})")]
    InvalidArgument { message: String, hint: String },

    #[error("canvas dimension limit exceeded: {message}")]
    DimensionLimit { message: String },

    #[error("scene complexity limit exceeded: {message}")]
    SceneLimit { message: String },

    #[error("font error: {message}")]
    Font { message: String },

    #[error("diagram error: {message}")]
    Diagram { message: String },

    #[error("render error: {message}")]
    Render { message: String },

    #[error("encode error: {message}")]
    Encode { message: String },

    #[error("template not found: `{id}`")]
    TemplateNotFound { id: String },

    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

impl ZStudioError {
    pub fn invalid_arg(message: impl Into<String>, hint: impl Into<String>) -> Self {
        Self::InvalidArgument {
            message: message.into(),
            hint: hint.into(),
        }
    }

    pub fn render(message: impl Into<String>) -> Self {
        Self::Render {
            message: message.into(),
        }
    }

    pub fn encode(message: impl Into<String>) -> Self {
        Self::Encode {
            message: message.into(),
        }
    }

    pub fn diagram(message: impl Into<String>) -> Self {
        Self::Diagram {
            message: message.into(),
        }
    }
}
