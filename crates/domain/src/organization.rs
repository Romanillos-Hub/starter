//! Organizations and who belongs to them. An organization is a tenant: all
//! that is done in the product is done inside one, and nobody sees another's.
//! What the other contexts take from here is `Member`: someone acting in one
//! organization, with their role in it.
//!
//! `Organization` and `Membership` are two aggregates with one repository,
//! because an organization is stored together with its first manager.
use time::OffsetDateTime;

mod error;
mod event;
mod factory;
mod member;
mod membership;
mod organization_id;
mod organization_name;
mod repository;
mod update;

pub use self::{
    error::OrganizationError,
    event::*,
    member::{ManagersOnly, Member, MemberRole},
    membership::{Membership, MembershipId},
    organization_id::OrganizationId,
    organization_name::OrganizationName,
    repository::*,
};

#[derive(Debug, Clone, PartialEq)]
pub struct Organization {
    id: OrganizationId,
    name: OrganizationName,
    created_at: OffsetDateTime,
    updated_at: OffsetDateTime,
}

impl Organization {
    pub fn id(&self) -> OrganizationId {
        self.id
    }
    pub fn name(&self) -> &OrganizationName {
        &self.name
    }
    pub fn created_at(&self) -> OffsetDateTime {
        self.created_at
    }
    pub fn updated_at(&self) -> OffsetDateTime {
        self.updated_at
    }
}
