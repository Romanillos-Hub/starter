//! `POST /activities/{id}/cancel`: call it off, saying why. The arguments of an
//! action are the document's `meta`.
use app::{command::CancelActivity, io::ActivityView};
use axum::extract::{Path, State, rejection::PathRejection};
use common::{
    auth::AuthActor,
    error::ApiError,
    jsonapi::{ActionDocument, Document},
};
use domain::activity::{ActivityId, CancellationReason};
use serde::Deserialize;

use super::activity_resource::{ActivityResource, activity_resource};

use crate::http::HttpState;

/// The `meta` of `CancelActivityDocument`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct CancelActivityArguments {
    reason: String,
}

pub(super) async fn handle(
    State(state): State<HttpState>,
    AuthActor(actor): AuthActor,
    id: Result<Path<ActivityId>, PathRejection>,
    document: ActionDocument,
) -> Result<Document<ActivityResource>, ApiError> {
    let Path(id) = id.map_err(ApiError::invalid_request)?;
    let CancelActivityArguments { reason } = document.arguments()?;
    let reason =
        CancellationReason::new(&reason).map_err(|e| ApiError::from(e).at("/meta/reason"))?;
    let cmd = CancelActivity {
        activity_id: id,
        actor,
        reason,
    };
    let activity = state.app.command.cancel_activity.handle(cmd).await?;
    Ok(Document::new(activity_resource(ActivityView::from(
        &activity,
    ))))
}
