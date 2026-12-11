//! How the OAuth endpoints answer: never cached, and failures in the OAuth
//! wire format (`error` / `error_description`), not the hub's
//! `{slug, message}`.
use axum::{
    Json,
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::Serialize;

#[derive(Serialize)]
struct OAuthError {
    error: &'static str,
    error_description: &'static str,
}

pub(super) fn error(
    status: StatusCode,
    error: &'static str,
    error_description: &'static str,
) -> Response {
    let mut response = no_store(Json(OAuthError {
        error,
        error_description,
    }));
    *response.status_mut() = status;
    response
}

/// Token responses must never be cached (RFC 6749 section 5.1).
pub(super) fn no_store(body: impl IntoResponse) -> Response {
    (
        [
            (header::CACHE_CONTROL, "no-store"),
            (header::PRAGMA, "no-cache"),
        ],
        body,
    )
        .into_response()
}
