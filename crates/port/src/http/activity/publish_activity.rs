//! `POST /activities/{id}/publish`: let the members see it and sign up.
use app::{command::PublishActivity, io::ActivityView};
use axum::extract::{Path, State, rejection::PathRejection};
use common::{auth::AuthActor, error::ApiError, jsonapi::Document};
use domain::activity::ActivityId;

use super::activity_resource::{ActivityResource, activity_resource};

use crate::http::HttpState;

pub(super) async fn handle(
    State(state): State<HttpState>,
    AuthActor(actor): AuthActor,
    id: Result<Path<ActivityId>, PathRejection>,
) -> Result<Document<ActivityResource>, ApiError> {
    let Path(id) = id.map_err(ApiError::invalid_request)?;
    let cmd = PublishActivity {
        activity_id: id,
        actor,
    };
    let activity = state.app.command.publish_activity.handle(cmd).await?;
    Ok(Document::new(activity_resource(ActivityView::from(
        &activity,
    ))))
}
