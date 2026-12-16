//! How every list is read a page at a time (`crate::paginate`), as
//! JSON:API's `page` parameters and `links.next`.
use axum::{
    extract::{FromRequestParts, OriginalUri, Query},
    http::request::Parts,
};

use super::{Document, PageLinks};
use crate::{
    error::ApiError,
    paginate::{Page, PageRequest},
};

pub(super) const SIZE: &str = "page[size]";
pub(super) const AFTER: &str = "page[after]";

/// Extractor: which page the client asks for. It also writes the answer,
/// because the link to the next page repeats the request.
#[derive(Debug)]
pub struct PageQuery {
    /// As the client wrote it, with the `/api` the router no longer sees.
    path: String,
    request: PageRequest,
}

impl PageQuery {
    /// What the query of the application takes.
    pub fn request(&self) -> PageRequest {
        self.request
    }

    /// The list document: one resource per item and where the next page is.
    pub fn document<T, R>(&self, page: Page<T>, resource: impl Fn(T) -> R) -> Document<Vec<R>> {
        let next = page.next.map(|cursor| {
            format!(
                "{}?page%5Bsize%5D={}&page%5Bafter%5D={cursor}",
                self.path,
                self.request.limit()
            )
        });
        Document {
            data: page.items.into_iter().map(resource).collect(),
            links: Some(PageLinks { next }),
        }
    }
}

impl<S: Send + Sync> FromRequestParts<S> for PageQuery {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, ApiError> {
        let Query(parameters) = Query::<Vec<(String, String)>>::try_from_uri(&parts.uri)
            .map_err(ApiError::invalid_request)?;
        let (mut size, mut after) = (None, None);
        // Any other parameter was refused by `jsonapi::layer`.
        for (name, value) in parameters {
            let wrong = |name| ApiError::invalid_request("not a page").at_parameter(name);
            match name.as_str() {
                SIZE => size = Some(value.parse().map_err(|_| wrong(SIZE))?),
                AFTER => after = Some(value.parse().map_err(|_| wrong(AFTER))?),
                _ => {}
            }
        }
        let Ok(OriginalUri(uri)) = OriginalUri::from_request_parts(parts, state).await;
        Ok(Self {
            path: uri.path().to_owned(),
            request: PageRequest::new(size, after),
        })
    }
}
