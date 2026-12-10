//! `POST /oauth/revoke` (RFC 7009): sign-out.
use std::sync::Arc;

use app::identity::Identity;
use axum::{
    Form,
    extract::{State, rejection::FormRejection},
    http::StatusCode,
    response::Response,
};
use serde::Deserialize;

use super::{error, no_store};

#[derive(Deserialize)]
pub(super) struct RevokeRequest {
    token: String,
    /// RFC 7009 lets the server ignore the hint. Only refresh tokens can be
    /// revoked here; anything else is simply an unknown token.
    #[serde(rename = "token_type_hint")]
    _token_type_hint: Option<String>,
}

/// RFC 7009: 200 with an empty body whether or not the token existed, so the
/// endpoint cannot be used to test tokens. 400 only for a malformed request.
pub(super) async fn handle(
    State(identity): State<Arc<Identity>>,
    form: Result<Form<RevokeRequest>, FormRejection>,
) -> Response {
    let Ok(Form(req)) = form else {
        return error(
            StatusCode::BAD_REQUEST,
            "invalid_request",
            "the form must carry `token`",
        );
    };
    match identity.revoke(&req.token).await {
        Ok(()) => no_store(StatusCode::OK),
        Err(e) => {
            tracing::error!(error = ?e, "revoke endpoint failed");
            error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "server_error",
                "internal error",
            )
        }
    }
}
