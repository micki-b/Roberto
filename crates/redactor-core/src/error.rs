use thiserror::Error;

#[derive(Debug, Error)]
pub enum Error {
    #[error("This PDF needs a password.")]
    PasswordNeeded,
    #[error("That password doesn't open this PDF.")]
    WrongPassword,
    #[error("This isn't a PDF Redactor can read: {0}")]
    Unreadable(String),
    /// The page uses something the rewriter can't interpret with certainty.
    #[error("{0}")]
    Unsupported(String),
    #[error("{0}")]
    Other(String),
}

pub type Result<T> = std::result::Result<T, Error>;

impl From<lopdf::Error> for Error {
    fn from(e: lopdf::Error) -> Self {
        Error::Unreadable(e.to_string())
    }
}

pub(crate) fn unsupported<T>(why: impl Into<String>) -> Result<T> {
    Err(Error::Unsupported(why.into()))
}
