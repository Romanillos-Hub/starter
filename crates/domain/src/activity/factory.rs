//! The two ways an `Activity` comes into existence: planned by a manager, or
//! rehydrated from storage.
use time::OffsetDateTime;

use super::{
    Activity, ActivityError, ActivityEvent, ActivityId, ActivityPlanned, ActivityState,
    ActivityTitle, CancellationReason, Places, Schedule,
};
use crate::organization::{Member, MembershipId, OrganizationId};

/// What a manager decides when planning one.
#[derive(Debug, Clone)]
pub struct NewActivity {
    pub title: ActivityTitle,
    pub schedule: Schedule,
    pub places: Places,
    pub leader: Option<MembershipId>,
}

/// Every field, as a repository stored it.
pub struct ActivityRecord {
    pub id: ActivityId,
    pub organization: OrganizationId,
    pub title: ActivityTitle,
    pub schedule: Schedule,
    pub places: Places,
    pub places_taken: u32,
    pub leader: Option<MembershipId>,
    pub state: ActivityState,
    pub cancellation_reason: Option<CancellationReason>,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

impl Activity {
    /// It starts as a draft, in the organization of whoever plans it.
    pub fn plan(
        id: ActivityId,
        by: &Member,
        new: NewActivity,
        now: OffsetDateTime,
    ) -> Result<(Self, Vec<ActivityEvent>), ActivityError> {
        by.must_manage()?;
        let activity = Self {
            id,
            organization: by.organization,
            title: new.title,
            schedule: new.schedule,
            places: new.places,
            places_taken: 0,
            leader: new.leader,
            state: ActivityState::Draft,
            cancellation_reason: None,
            created_at: now,
            updated_at: now,
        };
        let event = ActivityEvent::Planned(ActivityPlanned {
            activity_id: id,
            organization_id: by.organization,
            planned_by: by.user,
        });
        Ok((activity, vec![event]))
    }

    /// Rehydration constructor, for repositories only.
    pub fn rehydrate(record: ActivityRecord) -> Self {
        Self {
            id: record.id,
            organization: record.organization,
            title: record.title,
            schedule: record.schedule,
            places: record.places,
            places_taken: record.places_taken,
            leader: record.leader,
            state: record.state,
            cancellation_reason: record.cancellation_reason,
            created_at: record.created_at,
            updated_at: record.updated_at,
        }
    }
}
