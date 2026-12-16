//! `DELETE /memberships/{id}`: remove someone, or leave.
use app::command::RemoveMember;
use axum::{
    extract::{Path, State, rejection::PathRejection},
    http::StatusCode,
};
use common::{auth::AuthActor, error::ApiError};
use domain::organization::MembershipId;

use crate::http::HttpState;

pub(super) async fn handle(
    State(state): State<HttpState>,
    AuthActor(actor): AuthActor,
    id: Result<Path<MembershipId>, PathRejection>,
) -> Result<StatusCode, ApiError> {
    let Path(id) = id.map_err(ApiError::invalid_request)?;
    let cmd = RemoveMember {
        membership_id: id,
        actor,
    };
    state.app.command.remove_member.handle(cmd).await?;
    Ok(StatusCode::NO_CONTENT)
}
