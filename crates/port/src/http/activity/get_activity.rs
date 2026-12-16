//! `GET /activities/{id}`: one activity.
use app::query::GetActivity;
use axum::extract::{Path, State, rejection::PathRejection};
use common::{
    auth::AuthActor,
    error::ApiError,
    jsonapi::{Document, Parameters},
};
use domain::activity::ActivityId;

use super::activity_resource::{ActivityResource, activity_resource};
use crate::http::membership::{MembershipResource, membership_resource};

use crate::http::HttpState;

pub(super) async fn handle(
    State(state): State<HttpState>,
    AuthActor(actor): AuthActor,
    id: Result<Path<ActivityId>, PathRejection>,
    parameters: Parameters,
) -> Result<Document<ActivityResource, MembershipResource>, ApiError> {
    let Path(id) = id.map_err(ApiError::invalid_request)?;
    let query = GetActivity {
        activity_id: id,
        actor,
        with_leader: parameters.include(&["leader"])?.has("leader"),
    };
    let found = state.app.query.get_activity.handle(query).await?;
    let included = found
        .leader
        .map(|leader| leader.into_iter().map(membership_resource).collect());
    Ok(Document::new(activity_resource(found.activity)).with_included(included))
}
