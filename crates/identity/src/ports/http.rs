//! Two routers:
//!
//! - `router`: the OAuth 2.0 endpoints, `POST /oauth/token` (RFC 6749) and
//!   `POST /oauth/revoke` (RFC 7009). Unlike the rest of the hub's APIs they
//!   speak the OAuth wire format, not the hub's `{slug, message}`:
//!   form-encoded request, `error` / `error_description` on failure. That is
//!   what lets standard OAuth client libraries talk to them. Put this router
//!   under the strict `AUTH_RATE_LIMIT_PER_MINUTE` limit.
//! - `api_router`: the identity context's JSON API (`GET /me`), described by
//!   `api/openapi/identity.yaml`. Nest it under `/api` with the other
//!   contexts, under the general rate limit.
use std::{collections::BTreeMap, sync::Arc};

use axum::{
    Form, Json, Router,
    extract::{FromRequestParts, State, rejection::FormRejection},
    http::{StatusCode, header, request::Parts},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    app::{AccessTokenVerifier, Identity},
    domain::{IdentityError, UserId},
};

pub fn router(identity: Arc<Identity>) -> Router {
    Router::new()
        .route("/oauth/token", post(token))
        .route("/oauth/revoke", post(revoke))
        .with_state(identity)
}

/// `GET /me` (nest under `/api`). `verifier` checks bearer tokens with the
/// public key, as every other context's port does.
pub fn api_router(identity: Arc<Identity>, verifier: Arc<dyn AccessTokenVerifier>) -> Router {
    Router::new()
        .route("/me", get(me))
        .with_state(ApiState { identity, verifier })
}

#[derive(Deserialize)]
struct TokenRequest {
    grant_type: String,
    username: Option<String>,
    password: Option<String>,
    refresh_token: Option<String>,
}

#[derive(Serialize)]
struct TokenResponse {
    access_token: String,
    token_type: &'static str,
    expires_in: i64,
    refresh_token: String,
}

#[derive(Serialize)]
struct OAuthError {
    error: &'static str,
    error_description: &'static str,
}

async fn token(
    State(identity): State<Arc<Identity>>,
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
            identity.password_grant(&username, password).await
        }
        ("refresh_token", _, _, Some(refresh_token)) => {
            identity.refresh_grant(&refresh_token).await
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

#[derive(Deserialize)]
struct RevokeRequest {
    token: String,
    /// RFC 7009 lets the server ignore the hint. Only refresh tokens can be
    /// revoked here; anything else is simply an unknown token.
    #[serde(rename = "token_type_hint")]
    _token_type_hint: Option<String>,
}

/// RFC 7009: 200 with an empty body whether or not the token existed, so the
/// endpoint cannot be used to test tokens. 400 only for a malformed request.
async fn revoke(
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

// --- The JSON API: GET /api/me ---------------------------------------------

#[derive(Clone)]
struct ApiState {
    identity: Arc<Identity>,
    verifier: Arc<dyn AccessTokenVerifier>,
}

/// Wire types, matching `api/openapi/identity.yaml`.
#[derive(Serialize)]
struct MeResponse {
    id: Uuid,
    email: String,
    roles: Vec<String>,
}

/// The one error shape of every hub API.
#[derive(Serialize)]
struct ErrorBody {
    slug: &'static str,
    message: &'static str,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    params: BTreeMap<String, serde_json::Value>,
}

fn api_error(status: StatusCode, slug: &'static str, message: &'static str) -> Response {
    (
        status,
        Json(ErrorBody {
            slug,
            message,
            params: BTreeMap::new(),
        }),
    )
        .into_response()
}

fn unauthenticated() -> Response {
    api_error(
        StatusCode::UNAUTHORIZED,
        "unauthenticated",
        "authentication required",
    )
}

/// Extractor: the caller's id from a valid bearer token, or a 401.
struct Caller(UserId);

impl FromRequestParts<ApiState> for Caller {
    type Rejection = Response;

    // Verification is synchronous (offline, public key), hence `ready`.
    fn from_request_parts(
        parts: &mut Parts,
        state: &ApiState,
    ) -> impl Future<Output = Result<Self, Response>> + Send {
        std::future::ready(
            parts
                .headers
                .get(header::AUTHORIZATION)
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.strip_prefix("Bearer "))
                .and_then(|token| state.verifier.verify(token))
                .map(Caller)
                .ok_or_else(unauthenticated),
        )
    }
}

async fn me(State(state): State<ApiState>, Caller(user_id): Caller) -> Response {
    match state.identity.me(user_id).await {
        Ok(Some(me)) => Json(MeResponse {
            id: me.id.as_uuid(),
            email: me.email.as_str().to_owned(),
            roles: me.roles.iter().map(|r| r.as_str().to_owned()).collect(),
        })
        .into_response(),
        // A valid signature for a user who is gone or disabled: the token
        // outlived the account, so it no longer authenticates anyone.
        Ok(None) => unauthenticated(),
        Err(e) => {
            tracing::error!(error = ?e, "GET /me failed");
            api_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "internal-error",
                "internal error",
            )
        }
    }
}

fn error(status: StatusCode, error: &'static str, error_description: &'static str) -> Response {
    let mut response = no_store(Json(OAuthError {
        error,
        error_description,
    }));
    *response.status_mut() = status;
    response
}

/// Token responses must never be cached (RFC 6749 section 5.1).
fn no_store(body: impl IntoResponse) -> Response {
    (
        [
            (header::CACHE_CONTROL, "no-store"),
            (header::PRAGMA, "no-cache"),
        ],
        body,
    )
        .into_response()
}
