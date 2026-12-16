use domain::{
    activity::{Activity, ActivityId, ActivityState},
    organization::{MembershipId, OrganizationId},
};
use time::OffsetDateTime;

/// An activity as the queries return it.
#[derive(Debug, Clone, PartialEq)]
pub struct ActivityView {
    pub id: ActivityId,
    pub organization_id: OrganizationId,
    pub leader_id: Option<MembershipId>,
    pub title: String,
    pub starts_at: OffsetDateTime,
    pub ends_at: Option<OffsetDateTime>,
    pub places: u32,
    pub places_taken: u32,
    pub state: ActivityState,
    pub cancellation_reason: Option<String>,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

impl From<&Activity> for ActivityView {
    fn from(activity: &Activity) -> Self {
        Self {
            id: activity.id(),
            organization_id: activity.organization(),
            leader_id: activity.leader(),
            title: activity.title().as_str().to_owned(),
            starts_at: activity.schedule().starts_at(),
            ends_at: activity.schedule().ends_at(),
            places: activity.places().get(),
            places_taken: activity.places_taken(),
            state: activity.state(),
            cancellation_reason: activity
                .cancellation_reason()
                .map(|reason| reason.as_str().to_owned()),
            created_at: activity.created_at(),
            updated_at: activity.updated_at(),
        }
    }
}
