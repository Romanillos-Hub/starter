//! `GET /me` (under `/api`): the caller, as stored now.
use app::query::CurrentUser;
use axum::{Json, extract::State, http::StatusCode};
use common::{auth::AuthActor, error::ApiError};
use serde::Serialize;
use uuid::Uuid;

use crate::http::HttpState;

/// Wire types, matching `api/openapi/identity.yaml`.
#[derive(Serialize)]
pub(super) struct MeResponse {
    id: Uuid,
    email: String,
    roles: Vec<String>,
}

pub(super) async fn handle(
    State(state): State<HttpState>,
    AuthActor(actor): AuthActor,
) -> Result<Json<MeResponse>, ApiError> {
    match state
        .app
        .query
        .current_user
        .handle(CurrentUser { user_id: actor.id })
        .await
    {
        Ok(Some(me)) => Ok(Json(MeResponse {
            id: me.id.as_uuid(),
            email: me.email.as_str().to_owned(),
            roles: me.roles.iter().map(|r| r.as_str().to_owned()).collect(),
        })),
        // A valid signature for a user who is gone or disabled: the token
        // outlived the account, so it no longer authenticates anyone.
        Ok(None) => Err(ApiError::unauthenticated()),
        Err(e) => {
            tracing::error!(error = ?e, "GET /me failed");
            Err(ApiError::plain(
                StatusCode::INTERNAL_SERVER_ERROR,
                "internal-error",
                "internal error",
            ))
        }
    }
}
