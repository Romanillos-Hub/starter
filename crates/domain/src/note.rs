//! The Note aggregate. Fields are private and this module is the only place
//! that can build or change one, so an invalid Note cannot exist. One file
//! per concept: the value objects, `factory` (the constructors), `update`
//! (the changes), the access policy, events, errors and the repository.
use time::OffsetDateTime;

mod access_policy;
mod body;
mod error;
mod event;
mod factory;
mod note_id;
mod repository;
mod title;
mod update;

pub use self::{
    access_policy::{can_access, may_access},
    body::Body,
    error::NoteError,
    event::*,
    note_id::NoteId,
    repository::*,
    title::Title,
};
use crate::UserId;

#[derive(Debug, Clone, PartialEq)]
pub struct Note {
    id: NoteId,
    owner: UserId,
    title: Title,
    body: Body,
    created_at: OffsetDateTime,
    updated_at: OffsetDateTime,
}

impl Note {
    pub fn id(&self) -> NoteId {
        self.id
    }
    pub fn owner(&self) -> UserId {
        self.owner
    }
    pub fn title(&self) -> &Title {
        &self.title
    }
    pub fn body(&self) -> &Body {
        &self.body
    }
    pub fn created_at(&self) -> OffsetDateTime {
        self.created_at
    }
    pub fn updated_at(&self) -> OffsetDateTime {
        self.updated_at
    }
}
