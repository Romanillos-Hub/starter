//! `ActivityResource` of `api/openapi/activity.yaml`.
use app::io::ActivityView;
use common::jsonapi::{Resource, ResourceType, ToOne};
use serde::Serialize;
use time::OffsetDateTime;

use crate::http::{membership::MEMBERSHIPS, organization::ORGANIZATIONS};

/// `organization` is read-only for an edit; planning one names it.
pub(crate) const ACTIVITIES: ResourceType = ResourceType {
    name: "activities",
    read_only: &[
        "organization",
        "placesTaken",
        "state",
        "cancellationReason",
        "createdAt",
        "updatedAt",
    ],
};

pub(crate) type ActivityResource = Resource<ActivityAttributes, ActivityRelationships>;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ActivityAttributes {
    title: String,
    #[serde(with = "time::serde::rfc3339")]
    starts_at: OffsetDateTime,
    /// `null` when nobody knows yet. What can be empty is always present.
    #[serde(with = "time::serde::rfc3339::option")]
    ends_at: Option<OffsetDateTime>,
    places: u32,
    places_taken: u32,
    state: &'static str,
    cancellation_reason: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    updated_at: OffsetDateTime,
}

#[derive(Debug, Serialize)]
pub(crate) struct ActivityRelationships {
    organization: ToOne,
    leader: ToOne,
}

pub(crate) fn activity_resource(activity: ActivityView) -> ActivityResource {
    let attributes = ActivityAttributes {
        title: activity.title,
        starts_at: activity.starts_at,
        ends_at: activity.ends_at,
        places: activity.places,
        places_taken: activity.places_taken,
        state: activity.state.as_str(),
        cancellation_reason: activity.cancellation_reason,
        created_at: activity.created_at,
        updated_at: activity.updated_at,
    };
    Resource::new(&ACTIVITIES, activity.id, attributes).with_relationships(ActivityRelationships {
        organization: ToOne::new(&ORGANIZATIONS, activity.organization_id),
        leader: ToOne::optional(&MEMBERSHIPS, activity.leader_id),
    })
}
