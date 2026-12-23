//! What is refused before any handler runs.
use axum::{
    Router,
    extract::{Query, Request},
    http::{
        HeaderMap, Method, StatusCode,
        header::{ACCEPT, CACHE_CONTROL},
    },
    middleware::{self, Next},
    response::Response,
};

use super::{MEDIA_TYPE, NOT_STORED, parameters::Unread};
use crate::error::ApiError;

/// Put it on every router of the JSON API, after its routes:
///
/// - 406 when the client accepts JSON:API only with parameters we do not
///   support (extensions);
/// - 400 for a query parameter the endpoint does not have. A typo or an
///   `include` we ignored would look as if it had worked. Endpoints declare
///   nothing: a `GET` whose handler left one unread (`Parameters`) becomes
///   the 400, and no other method takes any;
/// - 405 as an error document (axum's own has no body).
///
/// It also marks every answer `Cache-Control: private, no-store`, because
/// what it says may depend on who asks: no CDN or browser keeps it. A handler
/// whose answer is the same for everyone may set its own header, which stays.
pub fn layer<S: Clone + Send + Sync + 'static>(router: Router<S>) -> Router<S> {
    router
        .method_not_allowed_fallback(|| async {
            ApiError::plain(
                StatusCode::METHOD_NOT_ALLOWED,
                "method-not-allowed",
                "this path does not answer that method",
            )
        })
        .layer(middleware::from_fn(check))
        .layer(middleware::map_response(not_stored))
}

async fn not_stored(mut response: Response) -> Response {
    response
        .headers_mut()
        .entry(CACHE_CONTROL)
        .or_insert(NOT_STORED);
    response
}

async fn check(mut request: Request, next: Next) -> Result<Response, ApiError> {
    if !can_be_answered(request.headers()) {
        return Err(ApiError::plain(
            StatusCode::NOT_ACCEPTABLE,
            "not-acceptable",
            "JSON:API extensions are not supported",
        ));
    }
    let Query(parameters) = Query::<Vec<(String, String)>>::try_from_uri(request.uri())
        .map_err(ApiError::invalid_request)?;
    let unread = Unread::new(parameters.into_iter().map(|(name, _)| name));
    // Reading has no effects to undo, so it can be judged afterwards.
    if [Method::GET, Method::HEAD].contains(request.method()) {
        request.extensions_mut().insert(unread.clone());
        let response = next.run(request).await;
        if !response.status().is_success() {
            return Ok(response);
        }
        unread.refuse()?;
        return Ok(response);
    }
    unread.refuse()?;
    Ok(next.run(request).await)
}

/// No `Accept`, `*/*` or another type: we answer JSON:API anyway. Only a
/// client that asks for JSON:API and always with an extension is refused.
fn can_be_answered(headers: &HeaderMap) -> bool {
    let mut asked = headers
        .get_all(ACCEPT)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| split(value, ','))
        .filter_map(parameters)
        .peekable();
    asked.peek().is_none()
        || asked.any(|names| names.iter().all(|name| name == "profile" || name == "q"))
}

/// Is this `Content-Type` JSON:API as we read it? A profile may be ignored;
/// any other parameter, `charset` included, must be refused.
pub(super) fn is_jsonapi(content_type: &str) -> bool {
    parameters(content_type).is_some_and(|names| names.iter().all(|name| name == "profile"))
}

/// The names of a media type's parameters, or `None` if it is not JSON:API.
fn parameters(media_type: &str) -> Option<Vec<String>> {
    let mut parts = split(media_type, ';').into_iter();
    let essence = parts.next()?.trim();
    essence.eq_ignore_ascii_case(MEDIA_TYPE).then(|| {
        parts
            .map(|part| {
                let name = part.split('=').next().unwrap_or_default();
                name.trim().to_ascii_lowercase()
            })
            .collect()
    })
}

/// Split a header value, leaving alone what is between quotes.
fn split(value: &str, separator: char) -> Vec<&str> {
    let mut quoted = false;
    value
        .split(|c| {
            if c == '"' {
                quoted = !quoted;
            }
            c == separator && !quoted
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use axum::http::HeaderValue;

    use super::*;

    fn accepts(value: &str) -> bool {
        let mut headers = HeaderMap::new();
        headers.insert(ACCEPT, HeaderValue::from_str(value).unwrap());
        can_be_answered(&headers)
    }

    #[test]
    fn a_body_is_json_api_with_at_most_a_profile() {
        for good in [
            "application/vnd.api+json",
            "Application/VND.API+JSON",
            "application/vnd.api+json; profile=\"https://example.org/a;b\"",
        ] {
            assert!(is_jsonapi(good), "{good}");
        }
        for bad in [
            "",
            "application/json",
            "application/vnd.api+json; charset=utf-8",
            "application/vnd.api+json; ext=\"https://jsonapi.org/ext/atomic\"",
        ] {
            assert!(!is_jsonapi(bad), "{bad}");
        }
    }

    #[test]
    fn only_a_client_that_insists_on_an_extension_is_refused() {
        assert!(can_be_answered(&HeaderMap::new()));
        for good in [
            "*/*",
            "application/json",
            "application/vnd.api+json",
            "application/vnd.api+json;q=0.9",
            "application/vnd.api+json; ext=\"a,b\", application/vnd.api+json",
            "image/avif,image/webp,*/*;q=0.8",
        ] {
            assert!(accepts(good), "{good}");
        }
        for bad in [
            "application/vnd.api+json; ext=\"a,b\"",
            "text/html, application/vnd.api+json; charset=utf-8",
        ] {
            assert!(!accepts(bad), "{bad}");
        }
    }
}
