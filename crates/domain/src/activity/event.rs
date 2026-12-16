//! Facts about activities, as a wire contract: see `note/event.rs`.
use serde::{Deserialize, Serialize};

use super::{ActivityId, SignUpId};
use crate::{UserId, organization::OrganizationId};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActivityPlanned {
    pub activity_id: ActivityId,
    pub organization_id: OrganizationId,
    pub planned_by: UserId,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActivityEdited {
    pub activity_id: ActivityId,
    pub edited_by: UserId,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActivityPublished {
    pub activity_id: ActivityId,
    pub organization_id: OrganizationId,
    pub published_by: UserId,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActivityCancelled {
    pub activity_id: ActivityId,
    pub organization_id: OrganizationId,
    pub cancelled_by: UserId,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SignedUp {
    pub sign_up_id: SignUpId,
    pub activity_id: ActivityId,
    pub user_id: UserId,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SignUpCancelled {
    pub sign_up_id: SignUpId,
    pub activity_id: ActivityId,
    pub cancelled_by: UserId,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ActivityEvent {
    Planned(ActivityPlanned),
    Edited(ActivityEdited),
    Published(ActivityPublished),
    Cancelled(ActivityCancelled),
    SignedUp(SignedUp),
    SignUpCancelled(SignUpCancelled),
}

impl ActivityEvent {
    pub const PLANNED: &'static str = "activities.ActivityPlanned";
    pub const EDITED: &'static str = "activities.ActivityEdited";
    pub const PUBLISHED: &'static str = "activities.ActivityPublished";
    pub const CANCELLED: &'static str = "activities.ActivityCancelled";
    pub const SIGNED_UP: &'static str = "activities.SignedUp";
    pub const SIGN_UP_CANCELLED: &'static str = "activities.SignUpCancelled";
}

impl common::messaging::DomainEvent for ActivityEvent {
    fn name(&self) -> &'static str {
        match self {
            Self::Planned(_) => Self::PLANNED,
            Self::Edited(_) => Self::EDITED,
            Self::Published(_) => Self::PUBLISHED,
            Self::Cancelled(_) => Self::CANCELLED,
            Self::SignedUp(_) => Self::SIGNED_UP,
            Self::SignUpCancelled(_) => Self::SIGN_UP_CANCELLED,
        }
    }

    fn payload(&self) -> serde_json::Value {
        let v = match self {
            Self::Planned(e) => serde_json::to_value(e),
            Self::Edited(e) => serde_json::to_value(e),
            Self::Published(e) => serde_json::to_value(e),
            Self::Cancelled(e) => serde_json::to_value(e),
            Self::SignedUp(e) => serde_json::to_value(e),
            Self::SignUpCancelled(e) => serde_json::to_value(e),
        };
        v.expect("events are plain data and always serialize")
    }
}
