//! `POST /sign-ups/{id}/cancel`: give the place up.
use app::{command::CancelSignUp, io::SignUpView};
use axum::extract::{Path, State, rejection::PathRejection};
use common::{auth::AuthActor, error::ApiError, jsonapi::Document};
use domain::activity::SignUpId;

use super::sign_up_resource::{SignUpResource, sign_up_resource};

use crate::http::HttpState;

pub(super) async fn handle(
    State(state): State<HttpState>,
    AuthActor(actor): AuthActor,
    id: Result<Path<SignUpId>, PathRejection>,
) -> Result<Document<SignUpResource>, ApiError> {
    let Path(id) = id.map_err(ApiError::invalid_request)?;
    let cmd = CancelSignUp {
        sign_up_id: id,
        actor,
    };
    let sign_up = state.app.command.cancel_sign_up.handle(cmd).await?;
    Ok(Document::new(sign_up_resource(&SignUpView::from(&sign_up))))
}
