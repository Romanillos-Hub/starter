//! Who may see and change a note.
use super::{Note, NoteError};
use crate::{Actor, Role, UserId};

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
    use time::OffsetDateTime;
    use uuid::Uuid;

    use super::*;
    use crate::note::{Body, NoteId, Title};

    fn person(role: Role) -> Actor {
        Actor {
            id: UserId::from_uuid(Uuid::now_v7()),
            role,
        }
    }

    #[test]
    fn only_the_owner_and_admins_may_access_a_note() {
        let ana = person(Role::Member);
        let (note, _) = Note::write(
            NoteId::generate(),
            &ana,
            Title::new("Lista de la compra").unwrap(),
            Body::new("Pan y aceite").unwrap(),
            OffsetDateTime::now_utc(),
        );
        assert!(can_access(&ana, &note).is_ok());
        assert!(can_access(&person(Role::Admin), &note).is_ok());
        assert!(matches!(
            can_access(&person(Role::Member), &note),
            Err(NoteError::NotFound)
        ));
    }
}
