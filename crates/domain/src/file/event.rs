//! Domain events are facts in the past tense. They are a wire contract, so
//! they carry primitives and ids, never other value objects. Besides the ids,
//! they are the only domain types that derive serde. Never rename one in production: add `...V2`.
//!
//! `blob_id` names the stored object that held the bytes: the event handler
//! that removes it from storage needs nothing else.
use serde::{Deserialize, Serialize};

use super::{BlobId, FileId};
use crate::UserId;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FileUploaded {
    pub file_id: FileId,
    pub owner_id: UserId,
    pub blob_id: BlobId,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FileReplaced {
    pub file_id: FileId,
    /// The owner, or an admin.
    pub replaced_by: UserId,
    /// The object that held the previous bytes; nothing points at it now.
    pub old_blob_id: BlobId,
    pub blob_id: BlobId,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FileDeleted {
    pub file_id: FileId,
    pub owner_id: UserId,
    pub deleted_by: UserId,
    /// The object that held the bytes; nothing points at it now.
    pub blob_id: BlobId,
}

#[derive(Debug, Clone, PartialEq)]
pub enum FileEvent {
    Uploaded(FileUploaded),
    Replaced(FileReplaced),
    Deleted(FileDeleted),
}

impl FileEvent {
    pub const UPLOADED: &'static str = "files.FileUploaded";
    pub const REPLACED: &'static str = "files.FileReplaced";
    pub const DELETED: &'static str = "files.FileDeleted";

    /// Stable wire name: `<context>.<EventName>`.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Uploaded(_) => Self::UPLOADED,
            Self::Replaced(_) => Self::REPLACED,
            Self::Deleted(_) => Self::DELETED,
        }
    }

    pub fn payload(&self) -> serde_json::Value {
        let v = match self {
            Self::Uploaded(e) => serde_json::to_value(e),
            Self::Replaced(e) => serde_json::to_value(e),
            Self::Deleted(e) => serde_json::to_value(e),
        };
        v.expect("events are plain data and always serialize")
    }
}

impl common::messaging::DomainEvent for FileEvent {
    fn name(&self) -> &'static str {
        FileEvent::name(self)
    }
    fn payload(&self) -> serde_json::Value {
        FileEvent::payload(self)
    }
}
