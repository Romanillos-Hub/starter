//! How errors cross layers. Each aggregate has its own error enum in the
//! domain; it implements `DomainError`, which is all a port needs: the
//! stable `slug` the frontend translates (listed in the `OpenAPI` spec), the
//! `params` its message mentions, and the `kind` that picks a status code.
//! With the `http` feature, `ApiError` is the ONE producer of error
//! responses, for every layer that refuses a request: the JSON:API error
//! document (`{"errors": [...]}`), so a client reads one shape only.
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
pub use self::http::{ApiError, InvalidAttributes};

#[cfg(feature = "http")]
mod http {
    use std::collections::BTreeMap;

    use axum::{
        http::{HeaderValue, StatusCode, header},
        response::{IntoResponse, Response},
    };
    use serde::Serialize;

    use super::{DomainError, ErrorKind};
    use crate::jsonapi::{MEDIA_TYPE, NOT_STORED};

    /// A refusal: one or more error objects and the status they answer with.
    #[derive(Debug)]
    pub struct ApiError {
        status: StatusCode,
        errors: Vec<ErrorObject>,
    }

    /// One JSON:API error object.
    #[derive(Debug, Serialize)]
    struct ErrorObject {
        /// The HTTP status, as text: the specification says so.
        status: String,
        /// The slug: a stable identifier the frontend translates.
        code: String,
        /// English text for developers; never shown to users, never parsed.
        title: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        source: Option<Source>,
        /// The values the translation mentions (`{"max": 120}`).
        #[serde(skip_serializing_if = "BTreeMap::is_empty")]
        meta: BTreeMap<&'static str, i64>,
    }

    /// Which part of the request is wrong.
    #[derive(Debug, Serialize)]
    #[serde(rename_all = "lowercase")]
    enum Source {
        /// A JSON pointer to a value that IS in the request body. Something
        /// missing is pointed at by what should contain it.
        Pointer(String),
        /// The name of a query parameter.
        Parameter(String),
    }

    #[derive(Serialize)]
    struct ErrorDocument {
        errors: Vec<ErrorObject>,
    }

    impl ApiError {
        pub fn plain(status: StatusCode, slug: &str, title: &str) -> Self {
            Self {
                status,
                errors: vec![ErrorObject {
                    status: status.as_str().to_owned(),
                    code: slug.to_owned(),
                    title: title.to_owned(),
                    source: None,
                    meta: BTreeMap::new(),
                }],
            }
        }

        pub fn unauthenticated() -> Self {
            Self::plain(
                StatusCode::UNAUTHORIZED,
                "unauthenticated",
                "authentication required",
            )
        }

        /// Malformed JSON or multipart, a missing member, an unknown
        /// parameter, an id of another kind. The reason goes to the log; say
        /// where with `at` or `at_parameter`.
        pub fn invalid_request(reason: impl std::fmt::Display) -> Self {
            tracing::debug!(%reason, "invalid request");
            Self::plain(
                StatusCode::BAD_REQUEST,
                "invalid-request",
                "the request is malformed",
            )
        }

        /// Point at the value of the body this is about: `/data/id`.
        #[must_use]
        pub fn at(self, pointer: impl Into<String>) -> Self {
            self.with_source(Source::Pointer(pointer.into()))
        }

        /// Name the query parameter this is about: `page[size]`.
        #[must_use]
        pub fn at_parameter(self, name: impl Into<String>) -> Self {
            self.with_source(Source::Parameter(name.into()))
        }

        /// Every error is built with exactly one object; only
        /// `InvalidAttributes` joins several, each with its source already.
        fn with_source(mut self, source: Source) -> Self {
            if let [error] = self.errors.as_mut_slice() {
                error.source = Some(source);
            }
            self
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
            let mut error = Self::plain(status, err.slug(), &err.to_string());
            error.errors[0].meta = err.params().into_iter().collect();
            error
        }
    }

    impl IntoResponse for ApiError {
        fn into_response(self) -> Response {
            let document = ErrorDocument {
                errors: self.errors,
            };
            let body = serde_json::to_vec(&document).expect("an error is plain data");
            // Not stored: refusals come from outside `jsonapi::layer` too
            // (the rate limiter, unknown routes).
            let headers = [
                (header::CONTENT_TYPE, HeaderValue::from_static(MEDIA_TYPE)),
                (header::CACHE_CONTROL, NOT_STORED),
            ];
            (self.status, headers, body).into_response()
        }
    }

    /// Turns the attributes of a request into value objects and collects
    /// every failure, so a form shows all its mistakes at once:
    ///
    /// ```ignore
    /// let mut invalid = InvalidAttributes::default();
    /// let title = invalid.check("title", Title::new(&attributes.title));
    /// let body = invalid.check("body", Body::new(&attributes.body));
    /// let (Some(title), Some(body)) = (title, body) else {
    ///     return Err(invalid.into());
    /// };
    /// ```
    #[derive(Debug, Default)]
    pub struct InvalidAttributes(Vec<ApiError>);

    impl InvalidAttributes {
        /// `name` as the JSON writes it (camelCase).
        pub fn check<T, E: Into<ApiError>>(
            &mut self,
            name: &str,
            result: Result<T, E>,
        ) -> Option<T> {
            result
                .map_err(|e| self.0.push(e.into().at(format!("/data/attributes/{name}"))))
                .ok()
        }
    }

    impl From<InvalidAttributes> for ApiError {
        /// One status for all of them: the one they share, else 400.
        fn from(invalid: InvalidAttributes) -> Self {
            let statuses: Vec<_> = invalid.0.iter().map(|e| e.status).collect();
            let status = match statuses.as_slice() {
                [first, rest @ ..] if rest.iter().all(|s| s == first) => *first,
                _ => StatusCode::BAD_REQUEST,
            };
            Self {
                status,
                errors: invalid.0.into_iter().flat_map(|e| e.errors).collect(),
            }
        }
    }
}
