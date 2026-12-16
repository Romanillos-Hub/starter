//! JSON:API 1.1 (<https://jsonapi.org/format/1.1/>): the one shape of every
//! body under `/api`. Four small parts, plain serde types, no macros:
//!
//! - `document`: what a route answers. `Document` holds a `Resource` or a
//!   page of them.
//! - `request`: what a route reads. `RequestDocument` refuses what does not
//!   belong to the endpoint and gives back the id and typed attributes.
//! - `page`: `page[size]`, `page[after]` and `links.next` for every list.
//! - `negotiation`: media types and unknown parameters, as a layer.
//!
//! Errors are `error::ApiError`, the only producer of error documents.
//!
//! What the specification leaves optional and no screen has asked for is not
//! here, and asking for it is a 400: `include`, sparse fieldsets, `sort`,
//! `filter`, extensions, profiles. Outside JSON:API altogether: `/oauth/*`
//! (OAuth's own format), multipart uploads and the bytes of a file.
mod document;
mod negotiation;
mod page;
mod request;

pub use self::{
    document::{Document, Identifier, NoRelationships, PageLinks, Resource, ToMany, ToOne},
    negotiation::layer,
    page::PageQuery,
    request::{RequestDocument, present},
};

pub const MEDIA_TYPE: &str = "application/vnd.api+json";

/// A kind of resource: one constant per kind, next to its wire type.
#[derive(Debug, Clone, Copy)]
pub struct ResourceType {
    /// The `type` member. The same word as the collection's path: `notes`.
    pub name: &'static str,
    /// Attributes and relationships a client sees but never sends: a request
    /// that carries one is a 403, not a silent no-op.
    pub read_only: &'static [&'static str],
}
