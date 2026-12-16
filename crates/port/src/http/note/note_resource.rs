//! `NoteResource` of `api/openapi/note.yaml`, written by hand to match it
//! (the hub has not adopted a server code generator; see the hub-backend
//! skill, references/openapi.md). Field names follow the spec (camelCase).
//! Wire types hold primitives and ids and derive serde; they go no further
//! inward than the port. Shared by every operation that answers with a note.
use app::io::NoteView;
use common::jsonapi::{Resource, ResourceType, ToOne};
use serde::Serialize;
use time::OffsetDateTime;

use crate::http::identity::USERS;

pub(super) const NOTES: ResourceType = ResourceType {
    name: "notes",
    read_only: &["owner", "createdAt", "updatedAt"],
};

pub(super) type NoteResource = Resource<NoteAttributes, NoteRelationships>;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct NoteAttributes {
    title: String,
    body: String,
    #[serde(with = "time::serde::rfc3339")]
    created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    updated_at: OffsetDateTime,
}

#[derive(Debug, Serialize)]
pub(super) struct NoteRelationships {
    owner: ToOne,
}

/// Read model -> wire type, field by field: the API and the read model can
/// then change independently.
pub(super) fn note_resource(note: NoteView) -> NoteResource {
    let attributes = NoteAttributes {
        title: note.title,
        body: note.body,
        created_at: note.created_at,
        updated_at: note.updated_at,
    };
    Resource::new(&NOTES, note.id, attributes).with_relationships(NoteRelationships {
        owner: ToOne::new(&USERS, note.owner_id),
    })
}
