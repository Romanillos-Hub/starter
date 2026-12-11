//! Who may see and change a file.
use super::{FileError, StoredFile};
use crate::{Actor, Role, UserId};

/// The owner and admins may see and change a file.
pub fn may_access(actor: &Actor, owner: UserId) -> bool {
    actor.role == Role::Admin || actor.id == owner
}

/// Repositories call this on every read and write. Refusal is `NotFound`,
/// never "forbidden": ids of other people's files cannot be probed.
pub fn can_access(actor: &Actor, file: &StoredFile) -> Result<(), FileError> {
    if may_access(actor, file.owner) {
        Ok(())
    } else {
        Err(FileError::NotFound)
    }
}

#[cfg(test)]
mod tests {
    use time::OffsetDateTime;
    use uuid::Uuid;

    use super::*;
    use crate::file::{Content, FileId};

    fn person(role: Role) -> Actor {
        Actor {
            id: UserId::from_uuid(Uuid::now_v7()),
            role,
        }
    }

    #[test]
    fn only_the_owner_and_admins_may_access_a_file() {
        let ana = person(Role::Member);
        let (file, _) = StoredFile::upload(
            FileId::generate(),
            &ana,
            Content::example("a.txt", 1),
            OffsetDateTime::now_utc(),
        );
        assert!(can_access(&ana, &file).is_ok());
        assert!(can_access(&person(Role::Admin), &file).is_ok());
        assert!(matches!(
            can_access(&person(Role::Member), &file),
            Err(FileError::NotFound)
        ));
    }
}
