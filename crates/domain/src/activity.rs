//! What an organization plans and its members sign up for. `Activity` guards
//! its places: a `SignUp` is made and cancelled through it, in the same
//! transaction, so the last place is never taken twice.
use time::OffsetDateTime;

mod activity_id;
mod activity_title;
mod cancellation_reason;
mod error;
mod event;
mod factory;
mod places;
mod repository;
mod schedule;
mod sign_up;
mod state;
mod update;

pub use self::{
    activity_id::ActivityId,
    activity_title::ActivityTitle,
    cancellation_reason::CancellationReason,
    error::ActivityError,
    event::*,
    factory::{ActivityRecord, NewActivity},
    places::Places,
    repository::*,
    schedule::Schedule,
    sign_up::{SignUp, SignUpId, SignUpState},
    state::ActivityState,
    update::ActivityChanges,
};
use crate::organization::{Member, MembershipId, OrganizationId};

#[derive(Debug, Clone, PartialEq)]
pub struct Activity {
    id: ActivityId,
    organization: OrganizationId,
    title: ActivityTitle,
    schedule: Schedule,
    places: Places,
    places_taken: u32,
    /// The member people ask about it.
    leader: Option<MembershipId>,
    state: ActivityState,
    cancellation_reason: Option<CancellationReason>,
    created_at: OffsetDateTime,
    updated_at: OffsetDateTime,
}

impl Activity {
    pub fn id(&self) -> ActivityId {
        self.id
    }
    pub fn organization(&self) -> OrganizationId {
        self.organization
    }
    pub fn title(&self) -> &ActivityTitle {
        &self.title
    }
    pub fn schedule(&self) -> Schedule {
        self.schedule
    }
    pub fn places(&self) -> Places {
        self.places
    }
    pub fn places_taken(&self) -> u32 {
        self.places_taken
    }
    pub fn leader(&self) -> Option<MembershipId> {
        self.leader
    }
    pub fn state(&self) -> ActivityState {
        self.state
    }
    pub fn cancellation_reason(&self) -> Option<&CancellationReason> {
        self.cancellation_reason.as_ref()
    }
    pub fn created_at(&self) -> OffsetDateTime {
        self.created_at
    }
    pub fn updated_at(&self) -> OffsetDateTime {
        self.updated_at
    }

    /// A draft does not exist for those who do not manage the organization.
    /// Queries apply the same rule in SQL.
    pub fn must_be_visible(&self, to: &Member) -> Result<(), ActivityError> {
        if self.organization == to.organization
            && (self.state != ActivityState::Draft || to.manages())
        {
            Ok(())
        } else {
            Err(ActivityError::NotFound)
        }
    }
}
