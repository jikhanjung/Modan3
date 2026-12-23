//! The error type of the core library.

use std::fmt;

/// Everything that can go wrong in the core, with enough detail to tell the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// A file could not be parsed; `line` is 1-based.
    Parse { line: usize, message: String },
    /// The data cannot be used for the requested computation.
    Invalid(String),
}

impl Error {
    pub(crate) fn parse(line: usize, message: impl Into<String>) -> Self {
        Self::Parse {
            line,
            message: message.into(),
        }
    }

    pub(crate) fn invalid(message: impl Into<String>) -> Self {
        Self::Invalid(message.into())
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Parse { line, message } => write!(f, "line {line}: {message}"),
            Self::Invalid(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;
