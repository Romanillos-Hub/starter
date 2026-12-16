//! HTTP port for `api/openapi/activity.yaml`: see `note.rs`. The example of
//! what the others do not need: relationships the client sets and empties,
//! `include`, `sort`, `filter`, and an action with arguments.
mod activity_resource;
mod cancel_activity;
mod edit_activity;
mod get_activity;
mod list_activities;
mod plan_activity;
mod publish_activity;

use axum::{
    Router,
    routing::{get, post},
};
use common::error::ApiError;
use domain::activity::{ActivityError, Schedule};
use serde::Deserialize;
use time::OffsetDateTime;

pub(super) use activity_resource::{ACTIVITIES, ActivityResource, activity_resource};

use super::HttpState;

pub fn router() -> Router<HttpState> {
    Router::new()
        .route(
            "/activities",
            get(list_activities::handle).post(plan_activity::handle),
        )
        .route(
            "/activities/{id}",
            get(get_activity::handle).patch(edit_activity::handle),
        )
        .route("/activities/{id}/publish", post(publish_activity::handle))
        .route("/activities/{id}/cancel", post(cancel_activity::handle))
}

/// A date and time as a client writes it, with any offset.
#[derive(Debug, Clone, Copy, Deserialize)]
struct SentMoment(#[serde(with = "time::serde::rfc3339")] OffsetDateTime);

impl SentMoment {
    fn check(self) -> Result<OffsetDateTime, ActivityError> {
        Schedule::moment(self.0)
    }
}

/// The refusals about one value of the body that planning and editing share.
fn located(e: ActivityError) -> ApiError {
    let at = match e {
        ActivityError::PlacesTaken(_) => "/data/attributes/places",
        ActivityError::LeaderUnknown => "/data/relationships/leader/data",
        ActivityError::OrganizationNotFound => "/data/relationships/organization/data",
        ActivityError::AlreadyExists => "/data/id",
        e => return e.into(),
    };
    ApiError::from(e).at(at)
}
