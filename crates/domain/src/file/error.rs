//! What can go wrong with a stored file, as the business says it.
use super::FileName;
use crate::{BoxError, DomainError, ErrorKind};

/// One error enum per bounded context. `slug()` is the stable identifier the
/// frontend translates (listed in `api/openapi/file.yaml`); `kind()` is all
/// a port needs to pick a status code.
#[derive(Debug, thiserror::Error)]
pub enum FileError {
    #[error("a file needs a name")]
    NameRequired,
    #[error("the file name can have at most {max} characters", max = FileName::MAX_CHARS)]
    NameTooLong,
    #[error("the file is empty")]
    Empty,
    /// The limit is configuration (`UPLOAD_MAX_BYTES`), so it travels with
    /// the error.
    #[error("a file can have at most {max} bytes")]
    TooLarge { max: u64 },
    #[error("the request has no file")]
    Missing,
    #[error("a file with this id already exists")]
    AlreadyExists,
    /// Also the answer for a file that exists but the actor may not see:
    /// to anyone but its owner and admins it does not exist.
    #[error("file not found")]
    NotFound,
    /// A signed link that was valid once and has expired.
    #[error("the link has expired")]
    LinkExpired,
    /// Infrastructure failure surfaced by an adapter. Never built in the domain.
    #[error("infrastructure failure")]
    Infra(#[source] BoxError),
}

impl DomainError for FileError {
    fn slug(&self) -> &'static str {
        match self {
            Self::NameRequired => "file-name-required",
            Self::NameTooLong => "file-name-too-long",
            Self::Empty => "file-empty",
            Self::TooLarge { .. } => "file-too-large",
            Self::Missing => "file-missing",
            Self::AlreadyExists => "file-already-exists",
            Self::NotFound => "file-not-found",
            Self::LinkExpired => "file-link-expired",
            Self::Infra(_) => "internal-error",
        }
    }

    fn params(&self) -> Vec<(&'static str, i64)> {
        match self {
            Self::NameTooLong => vec![("max", as_param(FileName::MAX_CHARS as u64))],
            // Bytes, and whole megabytes for a sentence a person reads.
            Self::TooLarge { max } => vec![
                ("max", as_param(*max)),
                ("maxMb", as_param((*max / 1_048_576).max(1))),
            ],
            _ => vec![],
        }
    }

    fn kind(&self) -> ErrorKind {
        match self {
            Self::NameRequired | Self::NameTooLong | Self::Empty | Self::Missing => {
                ErrorKind::IncorrectInput
            }
            Self::TooLarge { .. } => ErrorKind::TooLarge,
            Self::AlreadyExists => ErrorKind::Conflict,
            Self::NotFound => ErrorKind::NotFound,
            Self::LinkExpired => ErrorKind::Forbidden,
            Self::Infra(_) => ErrorKind::Internal,
        }
    }
}

impl FileError {
    pub fn infra(e: impl Into<BoxError>) -> Self {
        Self::Infra(e.into())
    }
}

fn as_param(n: u64) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn too_large_carries_the_configured_limit() {
        let err = FileError::TooLarge { max: 10_485_760 };
        assert_eq!(err.slug(), "file-too-large");
        assert_eq!(err.kind(), ErrorKind::TooLarge);
        assert_eq!(err.params(), vec![("max", 10_485_760), ("maxMb", 10)]);
    }
}
