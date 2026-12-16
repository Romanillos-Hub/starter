//! `GET /sign-ups/{id}`: one sign-up.
use app::query::GetSignUp;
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
    let query = GetSignUp {
        sign_up_id: id,
        actor,
    };
    let sign_up = state.app.query.get_sign_up.handle(query).await?;
    Ok(Document::new(sign_up_resource(&sign_up)))
}
