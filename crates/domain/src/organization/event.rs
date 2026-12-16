//! Facts about organizations, as a wire contract: see `note/event.rs`.
use serde::{Deserialize, Serialize};

use super::{MembershipId, OrganizationId};
use crate::UserId;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OrganizationRegistered {
    pub organization_id: OrganizationId,
    pub registered_by: UserId,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OrganizationRenamed {
    pub organization_id: OrganizationId,
    pub renamed_by: UserId,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MemberAdded {
    pub organization_id: OrganizationId,
    pub membership_id: MembershipId,
    pub user_id: UserId,
    pub added_by: UserId,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MemberRoleChanged {
    pub organization_id: OrganizationId,
    pub membership_id: MembershipId,
    pub role: String,
    pub changed_by: UserId,
}

/// They were removed, or they left (`removed_by` is then themselves).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MemberRemoved {
    pub organization_id: OrganizationId,
    pub membership_id: MembershipId,
    pub user_id: UserId,
    pub removed_by: UserId,
}

#[derive(Debug, Clone, PartialEq)]
pub enum OrganizationEvent {
    Registered(OrganizationRegistered),
    Renamed(OrganizationRenamed),
    MemberAdded(MemberAdded),
    MemberRoleChanged(MemberRoleChanged),
    MemberRemoved(MemberRemoved),
}

impl OrganizationEvent {
    pub const REGISTERED: &'static str = "organizations.OrganizationRegistered";
    pub const RENAMED: &'static str = "organizations.OrganizationRenamed";
    pub const MEMBER_ADDED: &'static str = "organizations.MemberAdded";
    pub const MEMBER_ROLE_CHANGED: &'static str = "organizations.MemberRoleChanged";
    pub const MEMBER_REMOVED: &'static str = "organizations.MemberRemoved";
}

impl common::messaging::DomainEvent for OrganizationEvent {
    fn name(&self) -> &'static str {
        match self {
            Self::Registered(_) => Self::REGISTERED,
            Self::Renamed(_) => Self::RENAMED,
            Self::MemberAdded(_) => Self::MEMBER_ADDED,
            Self::MemberRoleChanged(_) => Self::MEMBER_ROLE_CHANGED,
            Self::MemberRemoved(_) => Self::MEMBER_REMOVED,
        }
    }

    fn payload(&self) -> serde_json::Value {
        let v = match self {
            Self::Registered(e) => serde_json::to_value(e),
            Self::Renamed(e) => serde_json::to_value(e),
            Self::MemberAdded(e) => serde_json::to_value(e),
            Self::MemberRoleChanged(e) => serde_json::to_value(e),
            Self::MemberRemoved(e) => serde_json::to_value(e),
        };
        v.expect("events are plain data and always serialize")
    }
}
