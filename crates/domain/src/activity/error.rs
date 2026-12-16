//! What can go wrong with activities and sign-ups.
use common::error::as_param;

use super::{ActivityTitle, CancellationReason, Places};
use crate::{
    BoxError, DomainError, ErrorKind,
    organization::{ManagersOnly, OrganizationError},
};

#[derive(Debug, thiserror::Error)]
pub enum ActivityError {
    #[error("an activity needs a title")]
    TitleRequired,
    #[error("the title can have at most {max} characters", max = ActivityTitle::MAX_CHARS)]
    TitleTooLong,
    #[error("the date is too far away")]
    DateInvalid,
    #[error("an activity ends after it starts")]
    EndsBeforeStart,
    #[error("an activity has from {min} to {max} places", min = Places::MIN, max = Places::MAX)]
    PlacesInvalid,
    #[error("{0} places are already taken")]
    PlacesTaken(u32),
    #[error("cancelling needs a reason")]
    ReasonRequired,
    #[error("the reason can have at most {max} characters", max = CancellationReason::MAX_CHARS)]
    ReasonTooLong,
    #[error("the leader does not belong to the organization")]
    LeaderUnknown,
    #[error("an activity with this id already exists")]
    AlreadyExists,
    /// Also the answer for one of an organization the actor is not in, and
    /// for a draft they may not see.
    #[error("activity not found")]
    NotFound,
    #[error("organization not found")]
    OrganizationNotFound,
    #[error("only the managers of the organization can do this")]
    ManagersOnly,
    #[error("only members of the organization can sign up")]
    MembersOnly,
    #[error("only a draft can be published")]
    NotDraft,
    #[error("the activity has already started")]
    Started,
    #[error("the activity is cancelled")]
    Cancelled,
    #[error("the activity does not take sign-ups")]
    Closed,
    #[error("the activity has no places left")]
    Full,
    #[error("a sign-up with this id already exists")]
    SignUpAlreadyExists,
    #[error("this person is already signed up")]
    AlreadySignedUp,
    #[error("sign-up not found")]
    SignUpNotFound,
    #[error("the sign-up is already cancelled")]
    SignUpCancelled,
    /// Infrastructure failure surfaced by an adapter. Never built in the domain.
    #[error("infrastructure failure")]
    Infra(#[source] BoxError),
}

impl DomainError for ActivityError {
    fn slug(&self) -> &'static str {
        match self {
            Self::TitleRequired => "activity-title-required",
            Self::TitleTooLong => "activity-title-too-long",
            Self::DateInvalid => "activity-date-invalid",
            Self::EndsBeforeStart => "activity-ends-before-start",
            Self::PlacesInvalid => "activity-places-invalid",
            Self::PlacesTaken(_) => "activity-places-taken",
            Self::ReasonRequired => "activity-reason-required",
            Self::ReasonTooLong => "activity-reason-too-long",
            Self::LeaderUnknown => "activity-leader-unknown",
            Self::AlreadyExists => "activity-already-exists",
            Self::NotFound => "activity-not-found",
            Self::OrganizationNotFound => "organization-not-found",
            Self::ManagersOnly => "managers-only",
            Self::MembersOnly => "members-only",
            Self::NotDraft => "activity-not-draft",
            Self::Started => "activity-started",
            Self::Cancelled => "activity-cancelled",
            Self::Closed => "activity-closed",
            Self::Full => "activity-full",
            Self::SignUpAlreadyExists => "sign-up-already-exists",
            Self::AlreadySignedUp => "already-signed-up",
            Self::SignUpNotFound => "sign-up-not-found",
            Self::SignUpCancelled => "sign-up-cancelled",
            Self::Infra(_) => "internal-error",
        }
    }

    fn params(&self) -> Vec<(&'static str, i64)> {
        match self {
            Self::TitleTooLong => vec![("max", as_param(ActivityTitle::MAX_CHARS))],
            Self::PlacesInvalid => vec![("min", Places::MIN.into()), ("max", Places::MAX.into())],
            Self::PlacesTaken(taken) => vec![("taken", (*taken).into())],
            Self::ReasonTooLong => vec![("max", as_param(CancellationReason::MAX_CHARS))],
            _ => vec![],
        }
    }

    fn kind(&self) -> ErrorKind {
        match self {
            Self::TitleRequired
            | Self::TitleTooLong
            | Self::DateInvalid
            | Self::EndsBeforeStart
            | Self::PlacesInvalid
            | Self::ReasonRequired
            | Self::ReasonTooLong
            | Self::LeaderUnknown => ErrorKind::IncorrectInput,
            Self::PlacesTaken(_)
            | Self::AlreadyExists
            | Self::NotDraft
            | Self::Started
            | Self::Cancelled
            | Self::Closed
            | Self::Full
            | Self::SignUpAlreadyExists
            | Self::AlreadySignedUp
            | Self::SignUpCancelled => ErrorKind::Conflict,
            Self::NotFound | Self::OrganizationNotFound | Self::SignUpNotFound => {
                ErrorKind::NotFound
            }
            Self::ManagersOnly | Self::MembersOnly => ErrorKind::Forbidden,
            Self::Infra(_) => ErrorKind::Internal,
        }
    }
}

impl From<ManagersOnly> for ActivityError {
    fn from(_: ManagersOnly) -> Self {
        Self::ManagersOnly
    }
}

/// From asking for the `Member`: no organization, or not one of the actor's.
impl From<OrganizationError> for ActivityError {
    fn from(e: OrganizationError) -> Self {
        match e {
            OrganizationError::NotFound => Self::OrganizationNotFound,
            e => Self::infra(e),
        }
    }
}

impl ActivityError {
    pub fn infra(e: impl Into<BoxError>) -> Self {
        Self::Infra(e.into())
    }
}
