//! The two ways a `Note` comes into existence: written by someone, or
//! rehydrated from storage.
use time::OffsetDateTime;

use super::{Body, Note, NoteEvent, NoteId, NoteWritten, Title};
use crate::{Actor, UserId};

impl Note {
    /// Business constructor: the only way to create a new note. The writer
    /// owns it. Its parts are already-valid value objects, so it cannot fail.
    pub fn write(
        id: NoteId,
        by: &Actor,
        title: Title,
        body: Body,
        now: OffsetDateTime,
    ) -> (Self, Vec<NoteEvent>) {
        let note = Self {
            id,
            owner: by.id,
            title,
            body,
            created_at: now,
            updated_at: now,
        };
        let event = NoteEvent::Written(NoteWritten {
            note_id: id.as_uuid(),
            owner_id: by.id.as_uuid(),
        });
        (note, vec![event])
    }

    /// Rehydration constructor, for repositories only. It trusts stored data
    /// and runs no business rules, so a rule added later never makes old rows
    /// unloadable.
    pub fn rehydrate(
        id: NoteId,
        owner: UserId,
        title: Title,
        body: Body,
        created_at: OffsetDateTime,
        updated_at: OffsetDateTime,
    ) -> Self {
        Self {
            id,
            owner,
            title,
            body,
            created_at,
            updated_at,
        }
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::Role;

    #[test]
    fn writing_makes_the_writer_the_owner_and_records_it() {
        let ana = Actor {
            id: UserId::from_uuid(Uuid::now_v7()),
            role: Role::Member,
        };
        let at = OffsetDateTime::now_utc();
        let (note, events) = Note::write(
            NoteId::generate(),
            &ana,
            Title::new("Idea").unwrap(),
            Body::new("").unwrap(),
            at,
        );
        assert_eq!(note.owner(), ana.id);
        assert_eq!((note.created_at(), note.updated_at()), (at, at));
        assert_eq!(
            events,
            vec![NoteEvent::Written(NoteWritten {
                note_id: note.id().as_uuid(),
                owner_id: ana.id.as_uuid(),
            })]
        );
    }
}
