//! How a `Note` changes: edited, or deleted. Each change returns the events
//! it caused; the repository stores them with the note.
use time::OffsetDateTime;

use super::{Body, Note, NoteDeleted, NoteEdited, NoteEvent, Title};
use crate::Actor;

impl Note {
    /// Replace title and body. Editing without changing anything is not an
    /// edit: nothing is recorded and `updated_at` stays, so a form saved
    /// twice does not reorder the list.
    pub fn edit(
        &mut self,
        by: &Actor,
        title: Title,
        body: Body,
        now: OffsetDateTime,
    ) -> Vec<NoteEvent> {
        if self.title == title && self.body == body {
            return Vec::new();
        }
        self.title = title;
        self.body = body;
        self.updated_at = now;
        vec![NoteEvent::Edited(NoteEdited {
            note_id: self.id.as_uuid(),
            edited_by: by.id.as_uuid(),
        })]
    }

    /// The fact that results from deleting this note. The repository
    /// removes the row and stores this event in the same transaction.
    pub fn delete(&self, by: &Actor) -> Vec<NoteEvent> {
        vec![NoteEvent::Deleted(NoteDeleted {
            note_id: self.id.as_uuid(),
            owner_id: self.owner.as_uuid(),
            deleted_by: by.id.as_uuid(),
        })]
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::{Role, UserId, note::NoteId};

    fn person(role: Role) -> Actor {
        Actor {
            id: UserId::from_uuid(Uuid::now_v7()),
            role,
        }
    }

    fn note_by(owner: &Actor) -> Note {
        let (note, _) = Note::write(
            NoteId::generate(),
            owner,
            Title::new("Lista de la compra").unwrap(),
            Body::new("Pan y aceite").unwrap(),
            OffsetDateTime::now_utc(),
        );
        note
    }

    #[test]
    fn editing_changes_the_note_and_records_who_did_it() {
        let ana = person(Role::Member);
        let mut note = note_by(&ana);
        let later = note.created_at() + time::Duration::seconds(5);
        let events = note.edit(
            &ana,
            Title::new("Nueva").unwrap(),
            Body::new("Texto").unwrap(),
            later,
        );
        assert_eq!(note.title().as_str(), "Nueva");
        assert_eq!(note.updated_at(), later);
        assert_eq!(events.len(), 1);
    }

    #[test]
    fn editing_without_changes_records_nothing() {
        let ana = person(Role::Member);
        let mut note = note_by(&ana);
        let before = note.clone();
        let events = note.edit(
            &ana,
            before.title().clone(),
            before.body().clone(),
            OffsetDateTime::now_utc() + time::Duration::hours(1),
        );
        assert_eq!(events, vec![]);
        assert_eq!(note, before);
    }

    #[test]
    fn deleting_records_who_did_it() {
        let ana = person(Role::Member);
        let admin = person(Role::Admin);
        let note = note_by(&ana);
        assert_eq!(
            note.delete(&admin),
            vec![NoteEvent::Deleted(NoteDeleted {
                note_id: note.id().as_uuid(),
                owner_id: ana.id.as_uuid(),
                deleted_by: admin.id.as_uuid(),
            })]
        );
    }
}
