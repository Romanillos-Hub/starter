//! The `StoredFile` aggregate: the facts about one file a person uploaded.
//! The bytes are not here; `blob` names the stored object that holds them.
//! Fields are private and this module is the only place that can build or
//! change one, so an invalid file record cannot exist. One file per
//! concept: the value objects, `factory` (the constructors), `update` (the
//! changes), the access policy, events, errors and the repository.
use time::OffsetDateTime;

mod access_policy;
mod blob_id;
mod byte_size;
mod content;
mod content_type;
mod error;
mod event;
mod factory;
mod file_id;
mod file_name;
mod repository;
mod update;

pub use self::{
    access_policy::{can_access, may_access},
    blob_id::BlobId,
    byte_size::ByteSize,
    content::Content,
    content_type::ContentType,
    error::FileError,
    event::*,
    file_id::FileId,
    file_name::FileName,
    repository::*,
};
use crate::UserId;

#[derive(Debug, Clone, PartialEq)]
pub struct StoredFile {
    id: FileId,
    owner: UserId,
    content: Content,
    uploaded_at: OffsetDateTime,
    updated_at: OffsetDateTime,
}

impl StoredFile {
    pub fn id(&self) -> FileId {
        self.id
    }
    pub fn owner(&self) -> UserId {
        self.owner
    }
    pub fn content(&self) -> &Content {
        &self.content
    }
    pub fn uploaded_at(&self) -> OffsetDateTime {
        self.uploaded_at
    }
    pub fn updated_at(&self) -> OffsetDateTime {
        self.updated_at
    }
}
