//! What can go wrong with a note, as the business says it.
use common::error::as_param;

use super::{Body, Title};
use crate::{BoxError, DomainError, ErrorKind};

/// One error enum per bounded context. `slug()` is the stable identifier the
/// frontend translates (listed in `api/openapi/notes.yaml`); `kind()` is all
/// a port needs to pick a status code.
#[derive(Debug, thiserror::Error)]
pub enum NoteError {
    #[error("a note needs a title")]
    TitleRequired,
    #[error("the title can have at most {max} characters", max = Title::MAX_CHARS)]
    TitleTooLong,
    #[error("the body can have at most {max} characters", max = Body::MAX_CHARS)]
    BodyTooLong,
    #[error("a note with this id already exists")]
    AlreadyExists,
    /// Also the answer for a note that exists but the actor may not see:
    /// to anyone but its owner and admins it does not exist.
    #[error("note not found")]
    NotFound,
    /// Infrastructure failure surfaced by an adapter. Never built in the domain.
    #[error("infrastructure failure")]
    Infra(#[source] BoxError),
}

impl DomainError for NoteError {
    fn slug(&self) -> &'static str {
        match self {
            Self::TitleRequired => "note-title-required",
            Self::TitleTooLong => "note-title-too-long",
            Self::BodyTooLong => "note-body-too-long",
            Self::AlreadyExists => "note-already-exists",
            Self::NotFound => "note-not-found",
            Self::Infra(_) => "internal-error",
        }
    }

    fn params(&self) -> Vec<(&'static str, i64)> {
        match self {
            Self::TitleTooLong => vec![("max", as_param(Title::MAX_CHARS))],
            Self::BodyTooLong => vec![("max", as_param(Body::MAX_CHARS))],
            _ => vec![],
        }
    }

    fn kind(&self) -> ErrorKind {
        match self {
            Self::TitleRequired | Self::TitleTooLong | Self::BodyTooLong => {
                ErrorKind::IncorrectInput
            }
            Self::AlreadyExists => ErrorKind::Conflict,
            Self::NotFound => ErrorKind::NotFound,
            Self::Infra(_) => ErrorKind::Internal,
        }
    }
}

impl NoteError {
    pub fn infra(e: impl Into<BoxError>) -> Self {
        Self::Infra(e.into())
    }
}
