//! What can go wrong with an organization and its members.
use common::error::as_param;

use super::{ManagersOnly, OrganizationName};
use crate::{BoxError, DomainError, ErrorKind};

#[derive(Debug, thiserror::Error)]
pub enum OrganizationError {
    #[error("an organization needs a name")]
    NameRequired,
    #[error("the name can have at most {max} characters", max = OrganizationName::MAX_CHARS)]
    NameTooLong,
    #[error("an organization with this id already exists")]
    AlreadyExists,
    /// Also the answer for one the actor does not belong to.
    #[error("organization not found")]
    NotFound,
    #[error("only the managers of the organization can do this")]
    ManagersOnly,
    #[error("a membership with this id already exists")]
    MembershipAlreadyExists,
    #[error("this person already belongs to the organization")]
    AlreadyMember,
    #[error("membership not found")]
    MembershipNotFound,
    #[error("nobody has an account with this email")]
    PersonUnknown,
    #[error("an organization needs at least one manager")]
    LastManager,
    /// Infrastructure failure surfaced by an adapter. Never built in the domain.
    #[error("infrastructure failure")]
    Infra(#[source] BoxError),
}

impl DomainError for OrganizationError {
    fn slug(&self) -> &'static str {
        match self {
            Self::NameRequired => "organization-name-required",
            Self::NameTooLong => "organization-name-too-long",
            Self::AlreadyExists => "organization-already-exists",
            Self::NotFound => "organization-not-found",
            Self::ManagersOnly => "managers-only",
            Self::MembershipAlreadyExists => "membership-already-exists",
            Self::AlreadyMember => "already-a-member",
            Self::MembershipNotFound => "membership-not-found",
            Self::PersonUnknown => "person-unknown",
            Self::LastManager => "last-manager",
            Self::Infra(_) => "internal-error",
        }
    }

    fn params(&self) -> Vec<(&'static str, i64)> {
        match self {
            Self::NameTooLong => vec![("max", as_param(OrganizationName::MAX_CHARS))],
            _ => vec![],
        }
    }

    fn kind(&self) -> ErrorKind {
        match self {
            Self::NameRequired | Self::NameTooLong | Self::PersonUnknown => {
                ErrorKind::IncorrectInput
            }
            Self::AlreadyExists
            | Self::MembershipAlreadyExists
            | Self::AlreadyMember
            | Self::LastManager => ErrorKind::Conflict,
            Self::NotFound | Self::MembershipNotFound => ErrorKind::NotFound,
            Self::ManagersOnly => ErrorKind::Forbidden,
            Self::Infra(_) => ErrorKind::Internal,
        }
    }
}

impl From<ManagersOnly> for OrganizationError {
    fn from(_: ManagersOnly) -> Self {
        Self::ManagersOnly
    }
}

impl OrganizationError {
    pub fn infra(e: impl Into<BoxError>) -> Self {
        Self::Infra(e.into())
    }
}
