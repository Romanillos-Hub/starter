//! JSON:API 1.1 (<https://jsonapi.org/format/1.1/>): the one shape of every
//! body under `/api`. Four small parts, plain serde types, no macros:
//!
//! - `document`: what a route answers. `Document` holds a `Resource` or a
//!   page of them.
//! - `request`: what a route reads. `RequestDocument` refuses what does not
//!   belong to the endpoint and gives back the id, typed attributes and the
//!   ids its relationships name; `ActionDocument` the arguments of an action.
//! - `parameters`: the query of a `GET`: `page[...]`, `sort`, `filter[...]`
//!   and `include`, each read by the handler that supports it.
//! - `negotiation`: media types and parameters nobody read, as a layer.
//!
//! Errors are `error::ApiError`, the only producer of error documents.
//!
//! What the specification leaves optional and no screen has asked for is not
//! here, and asking for it is a 400: sparse fieldsets, nested `include`
//! paths, writes to `/relationships/...` addresses, extensions, profiles. Outside JSON:API altogether: `/oauth/*`
//! (OAuth's own format), multipart uploads and the bytes of a file.
mod document;
mod negotiation;
mod parameters;
mod request;

use axum::http::HeaderValue;

pub use self::{
    document::{
        Document, Identifier, NoRelationships, NothingIncluded, PageLinks, Resource, ToMany, ToOne,
    },
    negotiation::layer,
    parameters::{Includes, Parameters},
    request::{ActionDocument, RequestDocument, RequestRelationships, nullable, present},
};

pub const MEDIA_TYPE: &str = "application/vnd.api+json";

/// `Cache-Control` of an answer that may depend on who asks.
pub(crate) const NOT_STORED: HeaderValue = HeaderValue::from_static("private, no-store");

/// A kind of resource: one constant per kind, next to its wire type.
#[derive(Debug, Clone, Copy)]
pub struct ResourceType {
    /// The `type` member. The same word as the collection's path: `notes`.
    pub name: &'static str,
    /// Attributes and relationships a client sees but never sends: a request
    /// that carries one is a 403, not a silent no-op.
    pub read_only: &'static [&'static str],
}
