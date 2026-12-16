//! That a person belongs to an organization, and as what.
use time::OffsetDateTime;

use super::{MemberRole, OrganizationId};
use crate::UserId;

mod factory;
mod update;

common::prefixed_id! {
    /// Chosen by the client.
    pub struct MembershipId("mbr");
}

#[derive(Debug, Clone, PartialEq)]
pub struct Membership {
    id: MembershipId,
    organization: OrganizationId,
    user: UserId,
    /// The address they were added with, kept here so that nobody has to ask
    /// the identity context who they are.
    email: String,
    role: MemberRole,
    created_at: OffsetDateTime,
    updated_at: OffsetDateTime,
}

impl Membership {
    pub fn id(&self) -> MembershipId {
        self.id
    }
    pub fn organization(&self) -> OrganizationId {
        self.organization
    }
    pub fn user(&self) -> UserId {
        self.user
    }
    pub fn email(&self) -> &str {
        &self.email
    }
    pub fn role(&self) -> MemberRole {
        self.role
    }
    pub fn created_at(&self) -> OffsetDateTime {
        self.created_at
    }
    pub fn updated_at(&self) -> OffsetDateTime {
        self.updated_at
    }
}
