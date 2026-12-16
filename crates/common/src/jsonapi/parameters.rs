//! The query of a `GET`. A handler reads the parameters it supports; what
//! is left unread is refused by `jsonapi::layer`, so there is no list of
//! them to keep in step with the code.
use std::{
    collections::BTreeSet,
    convert::Infallible,
    fmt::Display,
    str::FromStr,
    sync::{Arc, Mutex},
};

use axum::{
    extract::{FromRequestParts, OriginalUri, Query},
    http::request::Parts,
};

use super::{Document, PageLinks};
use crate::{
    error::ApiError,
    paginate::{Page, PageRequest, Sort, SortField, SortedCursor, SortedRequest},
};

const SIZE: &str = "page[size]";
const AFTER: &str = "page[after]";
const SORT: &str = "sort";
const INCLUDE: &str = "include";

/// The names nobody has read yet. Shared by the layer and the extractor.
#[derive(Debug, Clone)]
pub(super) struct Unread(Arc<Mutex<BTreeSet<String>>>);

impl Unread {
    pub(super) fn new(names: impl Iterator<Item = String>) -> Self {
        Self(Arc::new(Mutex::new(names.collect())))
    }

    pub(super) fn refuse(&self) -> Result<(), ApiError> {
        match self.0.lock().expect("no panic while held").first() {
            Some(name) => Err(unknown(name)),
            None => Ok(()),
        }
    }
}

fn unknown(name: &str) -> ApiError {
    ApiError::invalid_request("no such parameter").at_parameter(name)
}

/// Extractor: what the client asks of a `GET`, read piece by piece. It also
/// writes a list's answer, because `links.next` repeats the request.
#[derive(Debug)]
pub struct Parameters {
    /// As the client wrote it, with the `/api` the router no longer sees.
    path: String,
    given: Vec<(String, String)>,
    unread: Option<Unread>,
}

/// The relationships whose resources the client wants in `included`.
#[derive(Debug)]
pub struct Includes(Vec<String>);

impl Includes {
    pub fn has(&self, relationship: &str) -> bool {
        self.0.iter().any(|name| name == relationship)
    }
}

impl Parameters {
    fn read(&self, name: &str) -> Option<&str> {
        if let Some(unread) = &self.unread {
            unread.0.lock().expect("no panic while held").remove(name);
        }
        let mut values = self.given.iter().filter(|(given, _)| given == name);
        values.next_back().map(|(_, value)| value.as_str())
    }

    fn parse<T: FromStr<Err: Display>>(&self, name: &str) -> Result<Option<T>, ApiError> {
        self.read(name)
            .map(str::parse)
            .transpose()
            .map_err(|e| ApiError::invalid_request(e).at_parameter(name))
    }

    /// `filter[<name>]`, with one value.
    pub fn filter<T: FromStr<Err: Display>>(&self, name: &str) -> Result<Option<T>, ApiError> {
        self.parse(&format!("filter[{name}]"))
    }

    /// A filter the list makes no sense without. What belongs to an
    /// organization is listed for one organization.
    pub fn required_filter<T: FromStr<Err: Display>>(&self, name: &str) -> Result<T, ApiError> {
        self.filter(name)?.ok_or_else(|| {
            ApiError::invalid_request("missing filter").at_parameter(format!("filter[{name}]"))
        })
    }

    /// `include`: some of the relationships in `known`, separated by commas.
    pub fn include(&self, known: &[&str]) -> Result<Includes, ApiError> {
        let names: Vec<String> = self
            .read(INCLUDE)
            .unwrap_or_default()
            .split(',')
            .filter(|name| !name.is_empty())
            .map(str::to_owned)
            .collect();
        if names.iter().all(|name| known.contains(&name.as_str())) {
            Ok(Includes(names))
        } else {
            Err(ApiError::invalid_request("cannot be included").at_parameter(INCLUDE))
        }
    }

    /// The page of a list whose order is always the same.
    pub fn page(&self) -> Result<PageRequest, ApiError> {
        Ok(PageRequest::new(self.parse(SIZE)?, self.parse(AFTER)?))
    }

    /// The page of a list the client may order with `sort`.
    pub fn sorted_page<F: SortField>(
        &self,
        default: Sort<F>,
    ) -> Result<SortedRequest<F>, ApiError> {
        let sort = self.parse(SORT)?.unwrap_or(default);
        let after: Option<SortedCursor> = self.parse(AFTER)?;
        SortedRequest::new(self.parse(SIZE)?, sort, after)
            .map_err(|e| ApiError::invalid_request(e).at_parameter(AFTER))
    }

    /// The list document: one resource per item and where the next page is.
    pub fn document<T, C: Display, R>(
        &self,
        page: Page<T, C>,
        resource: impl Fn(T) -> R,
    ) -> Document<Vec<R>> {
        let next = page.next.map(|cursor| {
            let kept = self.given.iter().filter(|(name, _)| name != AFTER);
            let query = form_urlencoded::Serializer::new(String::new())
                .extend_pairs(kept)
                .append_pair(AFTER, &cursor.to_string())
                .finish();
            format!("{}?{query}", self.path)
        });
        Document {
            data: page.items.into_iter().map(resource).collect(),
            included: None,
            links: Some(PageLinks { next }),
        }
    }
}

impl<S: Send + Sync> FromRequestParts<S> for Parameters {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, ApiError> {
        let Query(given) = Query::try_from_uri(&parts.uri).map_err(ApiError::invalid_request)?;
        let uri: Result<OriginalUri, Infallible> =
            OriginalUri::from_request_parts(parts, state).await;
        let Ok(OriginalUri(uri)) = uri;
        Ok(Self {
            path: uri.path().to_owned(),
            given,
            unread: parts.extensions.get().cloned(),
        })
    }
}

#[cfg(test)]
mod tests {
    use axum::{Router, body::Body, extract::Request, http::StatusCode, routing::get};
    use http_body_util::BodyExt as _;
    use serde_json::{Value, json};
    use tower::ServiceExt as _;

    use super::*;
    use crate::jsonapi::layer;

    async fn tours(parameters: Parameters) -> Result<Document<Vec<String>>, ApiError> {
        let only: Option<u32> = parameters.filter("guide")?;
        let include = parameters.include(&["guide"])?;
        let _ = parameters.page()?;
        let page = Page {
            items: vec![format!("{only:?} {}", include.has("guide"))],
            next: Some("here&now"),
        };
        Ok(parameters.document(page, |item| item))
    }

    async fn ask(method: &str, uri: &str) -> (StatusCode, Value) {
        let routes = Router::new().route("/tours", get(tours).post(|| async { "written" }));
        let app = Router::new().nest("/api", layer(routes));
        let request = Request::builder().method(method).uri(uri);
        let response = app.oneshot(request.body(Body::empty()).unwrap()).await;
        let response = response.unwrap();
        let status = response.status();
        let body = response.into_body().collect().await.unwrap().to_bytes();
        (status, serde_json::from_slice(&body).unwrap_or_default())
    }

    #[tokio::test]
    async fn the_next_link_repeats_the_request_with_another_position() {
        let uri = "/api/tours?page[size]=2&filter[guide]=7&include=guide&page[after]=2";
        // `2` is no cursor; without it, the rest is kept as it was asked.
        assert_eq!(ask("GET", uri).await.0, StatusCode::BAD_REQUEST);
        let (status, body) = ask("GET", uri.strip_suffix("&page[after]=2").unwrap()).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["data"], json!(["Some(7) true"]));
        assert_eq!(
            body["links"]["next"],
            "/api/tours?page%5Bsize%5D=2&filter%5Bguide%5D=7&include=guide&page%5Bafter%5D=here%26now"
        );
    }

    #[tokio::test]
    async fn a_parameter_nobody_reads_or_understands_is_refused_by_name() {
        for (query, name) in [
            ("filter[town]=x", "filter[town]"),
            ("filter[guide]=x", "filter[guide]"),
            ("include=guide,town", "include"),
            ("include=guide.town", "include"),
            ("sort=name", "sort"),
            ("page[size]=x", "page[size]"),
            ("fields[tours]=name", "fields[tours]"),
        ] {
            let (status, body) = ask("GET", &format!("/api/tours?{query}")).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{query}");
            assert_eq!(body["errors"][0]["source"], json!({ "parameter": name }));
        }
        // Before anything is written, not after.
        let (status, _) = ask("POST", "/api/tours?include=guide").await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(ask("POST", "/api/tours").await.0, StatusCode::OK);
    }
}
