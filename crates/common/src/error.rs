//! How errors cross layers. Each aggregate has its own error enum in the
//! domain; it implements `DomainError`, which is all a port needs: the
//! stable `slug` the frontend translates (listed in the `OpenAPI` spec), the
//! `params` its message mentions, and the `kind` that picks a status code.
//! With the `http` feature, `ApiError` is the ONE place a domain error
//! becomes an HTTP response, in the one error shape of every hub API.
pub type BoxError = Box<dyn std::error::Error + Send + Sync>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    IncorrectInput,
    TooLarge,
    NotFound,
    Forbidden,
    Conflict,
    Internal,
}

pub trait DomainError: std::error::Error + Send + Sync + 'static {
    fn slug(&self) -> &'static str;
    fn kind(&self) -> ErrorKind;
    /// The values the message mentions, for the frontend's translation.
    fn params(&self) -> Vec<(&'static str, i64)> {
        Vec::new()
    }
}

/// A limit as a translation parameter.
pub fn as_param(n: usize) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

#[cfg(feature = "http")]
pub use self::http::{ApiError, ErrorBody};

#[cfg(feature = "http")]
mod http {
    use std::collections::BTreeMap;

    use axum::{
        Json,
        http::StatusCode,
        response::{IntoResponse, Response},
    };
    use serde::{Deserialize, Serialize};

    use super::{DomainError, ErrorKind};

    /// The one error shape of every hub API.
    #[derive(Debug, Serialize, Deserialize, PartialEq)]
    pub struct ErrorBody {
        /// Stable identifier; the frontend translates this.
        pub slug: String,
        /// English text for developers; never shown to users, never parsed.
        pub message: String,
        /// Values for the frontend to interpolate (`{"max": 120}`). Absent
        /// when there are none.
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        pub params: BTreeMap<String, serde_json::Value>,
    }

    #[derive(Debug)]
    pub struct ApiError {
        status: StatusCode,
        body: ErrorBody,
    }

    impl ApiError {
        pub fn plain(status: StatusCode, slug: &str, message: &str) -> Self {
            Self {
                status,
                body: ErrorBody {
                    slug: slug.to_owned(),
                    message: message.to_owned(),
                    params: BTreeMap::default(),
                },
            }
        }

        pub fn unauthenticated() -> Self {
            Self::plain(
                StatusCode::UNAUTHORIZED,
                "unauthenticated",
                "authentication required",
            )
        }

        /// Malformed JSON or multipart, a missing field, a path id that is
        /// not a UUID.
        pub fn invalid_request(rejection: impl std::fmt::Display) -> Self {
            tracing::debug!(%rejection, "invalid request");
            Self::plain(
                StatusCode::BAD_REQUEST,
                "invalid-request",
                "the request is malformed",
            )
        }

        pub fn status(&self) -> StatusCode {
            self.status
        }
    }

    impl<E: DomainError> From<E> for ApiError {
        fn from(err: E) -> Self {
            let status = match err.kind() {
                ErrorKind::IncorrectInput => StatusCode::BAD_REQUEST,
                ErrorKind::TooLarge => StatusCode::PAYLOAD_TOO_LARGE,
                ErrorKind::NotFound => StatusCode::NOT_FOUND,
                ErrorKind::Forbidden => StatusCode::FORBIDDEN,
                ErrorKind::Conflict => StatusCode::CONFLICT,
                ErrorKind::Internal => {
                    // The cause goes to the log, never to the client.
                    tracing::error!(error = ?err, "request failed with an internal error");
                    return Self::plain(
                        StatusCode::INTERNAL_SERVER_ERROR,
                        err.slug(),
                        "internal error",
                    );
                }
            };
            Self {
                status,
                body: ErrorBody {
                    slug: err.slug().to_owned(),
                    message: err.to_string(),
                    params: err
                        .params()
                        .into_iter()
                        .map(|(name, value)| (name.to_owned(), value.into()))
                        .collect(),
                },
            }
        }
    }

    impl IntoResponse for ApiError {
        fn into_response(self) -> Response {
            (self.status, Json(self.body)).into_response()
        }
    }
}
