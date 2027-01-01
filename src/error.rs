use thiserror::Error;

/// Errors in a binary record, a document, or a client's supported subset.
#[derive(Debug, Error)]
pub enum Error {
    #[error("invalid PAM magic {0:#010X}")]
    InvalidMagic(u32),
    #[error("unsupported PAM version {0}, expected 1 through 6")]
    VersionOutOfRange(i32),
    #[error("invalid {field}: {reason}")]
    Invalid { field: &'static str, reason: String },
    #[error("{context}: {source}")]
    At {
        context: String,
        #[source]
        source: Box<Error>,
    },
    #[error("PAM has {0} trailing bytes")]
    TrailingBytes(usize),
    #[error("invalid UTF-8 in PAM string: {0}")]
    Utf8(#[from] std::string::FromUtf8Error),
    #[error("PAM I/O error: {0}")]
    Io(#[from] std::io::Error),
}

impl Error {
    pub(crate) fn invalid(field: &'static str, reason: impl Into<String>) -> Self {
        Self::Invalid {
            field,
            reason: reason.into(),
        }
    }

    pub(crate) fn at(self, context: impl Into<String>) -> Self {
        Self::At {
            context: context.into(),
            source: Box::new(self),
        }
    }
}

pub type Result<T> = std::result::Result<T, Error>;
