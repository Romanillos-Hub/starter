//! `POST /memberships/{id}/demote`: make a manager a plain member.
use app::{command::DemoteMember, io::MembershipView};
use axum::extract::{Path, State, rejection::PathRejection};
use common::{auth::AuthActor, error::ApiError, jsonapi::Document};
use domain::organization::MembershipId;

use super::membership_resource::{MembershipResource, membership_resource};

use crate::http::HttpState;

pub(super) async fn handle(
    State(state): State<HttpState>,
    AuthActor(actor): AuthActor,
    id: Result<Path<MembershipId>, PathRejection>,
) -> Result<Document<MembershipResource>, ApiError> {
    let Path(id) = id.map_err(ApiError::invalid_request)?;
    let cmd = DemoteMember {
        membership_id: id,
        actor,
    };
    let membership = state.app.command.demote_member.handle(cmd).await?;
    let view = MembershipView::from(&membership);
    Ok(Document::new(membership_resource(view)))
}
