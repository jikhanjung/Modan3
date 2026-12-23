//! The error type of the core library.

use std::fmt;
use std::path::{Path, PathBuf};

use rusqlite::ErrorCode;

/// Everything that can go wrong in the core, with enough detail to tell the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// A file could not be parsed; `line` is 1-based.
    Parse { line: usize, message: String },
    /// The data cannot be used for the requested computation.
    Invalid(String),
    /// A file or folder could not be read or written.
    Io { path: PathBuf, message: String },
    /// The database refused an operation.
    Database(String),
    /// Another program is writing to the library. Trying again may work.
    Busy,
    /// The user stopped it.
    Cancelled,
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

    /// For `map_err` on file operations.
    pub(crate) fn io(path: &Path) -> impl FnOnce(std::io::Error) -> Self + '_ {
        move |e| Self::Io {
            path: path.to_path_buf(),
            message: e.to_string(),
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Parse { line, message } => write!(f, "line {line}: {message}"),
            Self::Invalid(message) => f.write_str(message),
            Self::Io { path, message } => write!(f, "{}: {message}", path.display()),
            Self::Database(message) => write!(f, "database: {message}"),
            Self::Busy => f.write_str("another program is using the library"),
            Self::Cancelled => f.write_str("cancelled"),
        }
    }
}

impl std::error::Error for Error {}

impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        match e.sqlite_error_code() {
            Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked) => Self::Busy,
            _ => Self::Database(e.to_string()),
        }
    }
}

pub type Result<T> = std::result::Result<T, Error>;
