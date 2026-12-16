//! `GET /me` (under `/api`): the caller, as stored now.
use app::query::GetMe;
use axum::{extract::State, http::StatusCode};
use common::{auth::AuthActor, error::ApiError, jsonapi::Document};

use super::user_resource::{UserResource, user_resource};
use crate::http::HttpState;

pub(super) async fn handle(
    State(state): State<HttpState>,
    AuthActor(actor): AuthActor,
) -> Result<Document<UserResource>, ApiError> {
    match state
        .app
        .query
        .get_me
        .handle(GetMe { user_id: actor.id })
        .await
    {
        Ok(Some(me)) => Ok(Document::new(user_resource(&me))),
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
