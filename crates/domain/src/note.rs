//! The Note aggregate. Fields are private and this module is the only place
//! that can build or change one, so an invalid Note cannot exist.
use time::OffsetDateTime;
use uuid::Uuid;

mod error;
mod event;
mod repository;

pub use self::{error::NoteError, event::*, repository::*};
use crate::{Actor, Role, UserId};

// --- Value objects -------------------------------------------------------

/// Chosen by the client (a UUID, v7 recommended), so writing a note can
/// answer `201` + `Location` without the command returning anything, and a
/// retried request cannot create a second note.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NoteId(Uuid);

impl NoteId {
    pub fn generate() -> Self {
        Self(Uuid::now_v7())
    }
    pub fn from_uuid(id: Uuid) -> Self {
        Self(id)
    }
    pub fn as_uuid(&self) -> Uuid {
        self.0
    }
}

/// Trimmed, 1 to 120 characters (characters, not bytes: "ñ" counts as one).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Title(String);

impl Title {
    pub const MAX_CHARS: usize = 120;

    pub fn new(raw: &str) -> Result<Self, NoteError> {
        let title = raw.trim();
        if title.is_empty() {
            Err(NoteError::TitleRequired)
        } else if title.chars().count() > Self::MAX_CHARS {
            Err(NoteError::TitleTooLong)
        } else {
            Ok(Self(title.to_owned()))
        }
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Up to 10 000 characters; may be empty. Kept exactly as written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Body(String);

impl Body {
    pub const MAX_CHARS: usize = 10_000;

    pub fn new(raw: &str) -> Result<Self, NoteError> {
        if raw.chars().count() > Self::MAX_CHARS {
            Err(NoteError::BodyTooLong)
        } else {
            Ok(Self(raw.to_owned()))
        }
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

// --- Aggregate -----------------------------------------------------------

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

// --- Access policy -------------------------------------------------------

/// The owner and admins may see and change a note.
pub fn may_access(actor: &Actor, owner: UserId) -> bool {
    actor.role == Role::Admin || actor.id == owner
}

/// Repositories call this on every read and write. Refusal is `NotFound`,
/// never "forbidden": ids of other people's notes cannot be probed.
pub fn can_access(actor: &Actor, note: &Note) -> Result<(), NoteError> {
    if may_access(actor, note.owner) {
        Ok(())
    } else {
        Err(NoteError::NotFound)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DomainError;

    fn person(role: Role) -> Actor {
        Actor {
            id: UserId::from_uuid(Uuid::now_v7()),
            role,
        }
    }

    fn now() -> OffsetDateTime {
        OffsetDateTime::now_utc()
    }

    fn note_by(owner: &Actor) -> Note {
        let (note, _) = Note::write(
            NoteId::generate(),
            owner,
            Title::new("Lista de la compra").unwrap(),
            Body::new("Pan y aceite").unwrap(),
            now(),
        );
        note
    }

    // scenario: notes / El título es obligatorio
    #[test]
    fn title_is_required_after_trimming() {
        for blank in ["", "   ", "\t\n"] {
            assert!(matches!(Title::new(blank), Err(NoteError::TitleRequired)));
        }
        assert_eq!(Title::new("  Hola  ").unwrap().as_str(), "Hola");
    }

    // scenario: notes / El título tiene como mucho 120 caracteres
    #[test]
    fn title_has_at_most_120_characters() {
        assert!(Title::new(&"ñ".repeat(120)).is_ok(), "chars, not bytes");
        assert!(Title::new(&format!("  {}  ", "a".repeat(120))).is_ok());
        let too_long = Title::new(&"a".repeat(121)).unwrap_err();
        assert!(matches!(too_long, NoteError::TitleTooLong));
        assert_eq!(too_long.slug(), "note-title-too-long");
        assert_eq!(too_long.params(), vec![("max", 120)]);
    }

    // scenario: notes / El texto tiene como mucho 10.000 caracteres
    #[test]
    fn body_has_at_most_10000_characters() {
        assert!(Body::new("").is_ok());
        assert!(Body::new(&"é".repeat(10_000)).is_ok());
        let too_long = Body::new(&"a".repeat(10_001)).unwrap_err();
        assert!(matches!(too_long, NoteError::BodyTooLong));
        assert_eq!(too_long.params(), vec![("max", 10_000)]);
    }

    #[test]
    fn writing_makes_the_writer_the_owner_and_records_it() {
        let ana = person(Role::Member);
        let at = now();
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
            now() + time::Duration::hours(1),
        );
        assert_eq!(events, vec![]);
        assert_eq!(note, before);
    }

    #[test]
    fn only_the_owner_and_admins_may_access_a_note() {
        let ana = person(Role::Member);
        let note = note_by(&ana);
        assert!(can_access(&ana, &note).is_ok());
        assert!(can_access(&person(Role::Admin), &note).is_ok());
        assert!(matches!(
            can_access(&person(Role::Member), &note),
            Err(NoteError::NotFound)
        ));
    }
}
