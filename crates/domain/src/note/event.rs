//! Domain events are facts in the past tense. They are a wire contract, so
//! they carry primitives and ids, never other value objects. Besides the ids,
//! they are the only domain types that derive serde. Never rename one in production: add `...V2`.
use serde::{Deserialize, Serialize};

use super::NoteId;
use crate::UserId;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NoteWritten {
    pub note_id: NoteId,
    pub owner_id: UserId,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NoteEdited {
    pub note_id: NoteId,
    /// The owner, or an admin.
    pub edited_by: UserId,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NoteDeleted {
    pub note_id: NoteId,
    pub owner_id: UserId,
    pub deleted_by: UserId,
}

#[derive(Debug, Clone, PartialEq)]
pub enum NoteEvent {
    Written(NoteWritten),
    Edited(NoteEdited),
    Deleted(NoteDeleted),
}

impl NoteEvent {
    pub const WRITTEN: &'static str = "notes.NoteWritten";
    pub const EDITED: &'static str = "notes.NoteEdited";
    pub const DELETED: &'static str = "notes.NoteDeleted";

    /// Stable wire name: `<context>.<EventName>`.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Written(_) => Self::WRITTEN,
            Self::Edited(_) => Self::EDITED,
            Self::Deleted(_) => Self::DELETED,
        }
    }

    pub fn payload(&self) -> serde_json::Value {
        let v = match self {
            Self::Written(e) => serde_json::to_value(e),
            Self::Edited(e) => serde_json::to_value(e),
            Self::Deleted(e) => serde_json::to_value(e),
        };
        v.expect("events are plain data and always serialize")
    }
}

impl common::messaging::DomainEvent for NoteEvent {
    fn name(&self) -> &'static str {
        NoteEvent::name(self)
    }
    fn payload(&self) -> serde_json::Value {
        NoteEvent::payload(self)
    }
}
