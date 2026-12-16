//! How a `Note` changes: edited, or deleted. Each change returns the events
//! it caused; the repository stores them with the note.
use time::OffsetDateTime;

use super::{Body, Note, NoteDeleted, NoteEdited, NoteEvent, Title};
use crate::Actor;

impl Note {
    /// Change the title, the body or both; what is `None` stays as it is.
    /// Editing without changing anything is not an edit: nothing is recorded
    /// and `updated_at` stays, so a form saved twice does not reorder the list.
    pub fn edit(
        &mut self,
        by: &Actor,
        title: Option<Title>,
        body: Option<Body>,
        now: OffsetDateTime,
    ) -> Vec<NoteEvent> {
        let title = title.unwrap_or_else(|| self.title.clone());
        let body = body.unwrap_or_else(|| self.body.clone());
        if self.title == title && self.body == body {
            return Vec::new();
        }
        self.title = title;
        self.body = body;
        self.updated_at = now;
        vec![NoteEvent::Edited(NoteEdited {
            note_id: self.id,
            edited_by: by.id,
        })]
    }

    /// The fact that results from deleting this note. The repository
    /// removes the row and stores this event in the same transaction.
    pub fn delete(&self, by: &Actor) -> Vec<NoteEvent> {
        vec![NoteEvent::Deleted(NoteDeleted {
            note_id: self.id,
            owner_id: self.owner,
            deleted_by: by.id,
        })]
    }
}

#[cfg(test)]
mod tests {

    use super::*;
    use crate::{Role, UserId, note::NoteId};

    fn person(role: Role) -> Actor {
        Actor {
            id: UserId::generate(),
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
        let events = note.edit(&ana, Some(Title::new("Nueva").unwrap()), None, later);
        assert_eq!(note.title().as_str(), "Nueva");
        assert_eq!(note.body().as_str(), "Pan y aceite", "not mentioned: kept");
        assert_eq!(note.updated_at(), later);
        assert_eq!(events.len(), 1);
    }

    #[test]
    fn editing_without_changes_records_nothing() {
        let ana = person(Role::Member);
        let mut note = note_by(&ana);
        let before = note.clone();
        let later = before.updated_at() + time::Duration::hours(1);
        let same = (Some(before.title().clone()), Some(before.body().clone()));
        for (title, body) in [same, (None, None)] {
            assert_eq!(note.edit(&ana, title, body, later), vec![]);
            assert_eq!(note, before);
        }
    }

    #[test]
    fn deleting_records_who_did_it() {
        let ana = person(Role::Member);
        let admin = person(Role::Admin);
        let note = note_by(&ana);
        assert_eq!(
            note.delete(&admin),
            vec![NoteEvent::Deleted(NoteDeleted {
                note_id: note.id(),
                owner_id: ana.id,
                deleted_by: admin.id,
            })]
        );
    }
}
