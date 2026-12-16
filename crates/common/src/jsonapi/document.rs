//! What a route answers.
use std::fmt::Display;

use axum::{
    http::{HeaderValue, StatusCode, Uri, header},
    response::{IntoResponse, Response},
};
use serde::Serialize;

use super::{MEDIA_TYPE, ResourceType};

/// The whole body: `data` is a `Resource`, or a `Vec` of them in a list. `I`
/// is the resource an `include` brings: an untagged enum when there are several.
#[derive(Debug, Serialize)]
pub struct Document<D, I = NothingIncluded> {
    pub data: D,
    /// The resources `data` refers to, each once. Only when asked for.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub included: Option<Vec<I>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub links: Option<PageLinks>,
}

impl<D> Document<D> {
    pub fn new(data: D) -> Self {
        Self {
            data,
            included: None,
            links: None,
        }
    }

    /// `None` when the client did not ask for an `include`.
    #[must_use]
    pub fn with_included<I>(self, included: Option<Vec<I>>) -> Document<D, I> {
        Document {
            data: self.data,
            included,
            links: self.links,
        }
    }
}

impl<A: Serialize, R: Serialize> Document<Resource<A, R>> {
    /// The answer of a `POST` to `collection` that made this resource: 201
    /// and where it is. Give it the `OriginalUri`, which still has `/api`.
    pub fn created(self, collection: &Uri) -> Response {
        let location = format!("{}/{}", collection.path(), self.data.id);
        let headers = [(header::LOCATION, location)];
        (StatusCode::CREATED, headers, self).into_response()
    }
}

/// For an endpoint that takes no `include`.
#[derive(Debug, Serialize)]
pub enum NothingIncluded {}

impl<D: Serialize, I: Serialize> IntoResponse for Document<D, I> {
    fn into_response(self) -> Response {
        let body = serde_json::to_vec(&self).expect("wire types are plain data");
        let content_type = HeaderValue::from_static(MEDIA_TYPE);
        ([(header::CONTENT_TYPE, content_type)], body).into_response()
    }
}

/// `links` of a list.
#[derive(Debug, Serialize)]
pub struct PageLinks {
    /// Where the next page is; `null` on the last one. Always present.
    pub next: Option<String>,
}

/// One entity: `A` is its struct of attributes, `R` its struct of
/// relationships (`ToOne` and `ToMany` fields).
#[derive(Debug, Serialize)]
pub struct Resource<A, R = NoRelationships> {
    #[serde(rename = "type")]
    kind: &'static str,
    id: String,
    attributes: A,
    #[serde(skip_serializing_if = "Option::is_none")]
    relationships: Option<R>,
}

/// For a resource that refers to no other.
#[derive(Debug, Serialize)]
pub enum NoRelationships {}

impl<A> Resource<A> {
    pub fn new(kind: &ResourceType, id: impl Display, attributes: A) -> Self {
        Self {
            kind: kind.name,
            id: id.to_string(),
            attributes,
            relationships: None,
        }
    }

    #[must_use]
    pub fn with_relationships<R>(self, relationships: R) -> Resource<A, R> {
        Resource {
            kind: self.kind,
            id: self.id,
            attributes: self.attributes,
            relationships: Some(relationships),
        }
    }
}

/// Names a resource without showing it.
#[derive(Debug, Serialize)]
pub struct Identifier {
    #[serde(rename = "type")]
    kind: &'static str,
    id: String,
}

impl Identifier {
    pub fn new(kind: &ResourceType, id: impl Display) -> Self {
        Self {
            kind: kind.name,
            id: id.to_string(),
        }
    }
}

/// A relationship to one resource, or to none (`null`). It carries the id
/// this row already has: naming the other resource reads nothing.
#[derive(Debug, Serialize)]
pub struct ToOne {
    data: Option<Identifier>,
}

impl ToOne {
    pub fn new(kind: &ResourceType, id: impl Display) -> Self {
        Self {
            data: Some(Identifier::new(kind, id)),
        }
    }

    pub fn optional(kind: &ResourceType, id: Option<impl Display>) -> Self {
        Self {
            data: id.map(|id| Identifier::new(kind, id)),
        }
    }
}

/// A relationship to any number of resources.
#[derive(Debug, Serialize)]
pub struct ToMany {
    data: Vec<Identifier>,
}

impl ToMany {
    pub fn new(kind: &ResourceType, ids: impl IntoIterator<Item = impl Display>) -> Self {
        Self {
            data: ids
                .into_iter()
                .map(|id| Identifier::new(kind, id))
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{json, to_value};

    use super::*;

    const TOURS: ResourceType = ResourceType {
        name: "tours",
        read_only: &[],
    };
    const GUIDES: ResourceType = ResourceType {
        name: "guides",
        read_only: &[],
    };

    #[derive(Serialize)]
    struct Attributes {
        name: &'static str,
    }

    #[derive(Serialize)]
    struct Relationships {
        guide: ToOne,
        substitute: ToOne,
        visitors: ToMany,
    }

    #[test]
    fn a_resource_names_the_ones_it_refers_to() {
        let tour = Resource::new(&TOURS, "tour_1", Attributes { name: "Río" }).with_relationships(
            Relationships {
                guide: ToOne::new(&GUIDES, "guid_1"),
                substitute: ToOne::optional(&GUIDES, None::<&str>),
                visitors: ToMany::new(&GUIDES, ["guid_2", "guid_3"]),
            },
        );
        assert_eq!(
            to_value(Document::new(tour)).unwrap(),
            json!({ "data": {
                "type": "tours",
                "id": "tour_1",
                "attributes": { "name": "Río" },
                "relationships": {
                    "guide": { "data": { "type": "guides", "id": "guid_1" } },
                    "substitute": { "data": null },
                    "visitors": { "data": [
                        { "type": "guides", "id": "guid_2" },
                        { "type": "guides", "id": "guid_3" },
                    ] },
                },
            } })
        );
    }

    #[test]
    fn without_relationships_the_member_is_absent() {
        let tour = Resource::new(&TOURS, "tour_1", Attributes { name: "Río" });
        assert_eq!(
            to_value(tour).unwrap(),
            json!({ "type": "tours", "id": "tour_1", "attributes": { "name": "Río" } })
        );
    }

    #[test]
    fn the_last_page_says_there_is_no_next() {
        assert_eq!(
            to_value(PageLinks { next: None }).unwrap(),
            json!({ "next": null })
        );
    }
}
