//! `POST /oauth/token` (RFC 6749): the password and `refresh_token` grants.
use std::sync::Arc;

use app::{
    Application,
    command::{PasswordGrant, RefreshGrant},
};
use axum::{
    Form, Json,
    extract::{State, rejection::FormRejection},
    http::StatusCode,
    response::Response,
};
use domain::identity::IdentityError;
use serde::{Deserialize, Serialize};

use super::oauth_response::{error, no_store};

#[derive(Deserialize)]
pub(super) struct TokenRequest {
    grant_type: String,
    username: Option<String>,
    password: Option<String>,
    refresh_token: Option<String>,
}

#[derive(Serialize)]
pub(super) struct TokenResponse {
    access_token: String,
    token_type: &'static str,
    expires_in: i64,
    refresh_token: String,
}

pub(super) async fn handle(
    State(app): State<Arc<Application>>,
    form: Result<Form<TokenRequest>, FormRejection>,
) -> Response {
    let Ok(Form(req)) = form else {
        return error(
            StatusCode::BAD_REQUEST,
            "invalid_request",
            "malformed form body",
        );
    };
    let result = match (
        req.grant_type.as_str(),
        req.username,
        req.password,
        req.refresh_token,
    ) {
        ("password", Some(username), Some(password), _) => {
            app.command
                .password_grant
                .handle(PasswordGrant { username, password })
                .await
        }
        ("refresh_token", _, _, Some(refresh_token)) => {
            app.command
                .refresh_grant
                .handle(RefreshGrant { refresh_token })
                .await
        }
        ("password" | "refresh_token", ..) => {
            return error(
                StatusCode::BAD_REQUEST,
                "invalid_request",
                "missing parameter",
            );
        }
        _ => {
            return error(
                StatusCode::BAD_REQUEST,
                "unsupported_grant_type",
                "use password or refresh_token",
            );
        }
    };
    match result {
        Ok(pair) => no_store(Json(TokenResponse {
            access_token: pair.access_token,
            token_type: "Bearer",
            expires_in: pair.expires_in,
            refresh_token: pair.refresh_token,
        })),
        // One answer for every credential failure: no hint about which part
        // was wrong or whether the account exists.
        Err(IdentityError::InvalidCredentials) => error(
            StatusCode::BAD_REQUEST,
            "invalid_grant",
            "invalid credentials",
        ),
        Err(IdentityError::InvalidRefreshToken) => error(
            StatusCode::BAD_REQUEST,
            "invalid_grant",
            "invalid refresh token",
        ),
        Err(e) => {
            tracing::error!(error = ?e, "token endpoint failed");
            error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "server_error",
                "internal error",
            )
        }
    }
}
