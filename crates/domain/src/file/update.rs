//! How a `StoredFile` changes: its bytes replaced, or deleted. Each change
//! returns the events it caused; the repository stores them with the file.
use time::OffsetDateTime;

use super::{Content, FileDeleted, FileEvent, FileReplaced, StoredFile};
use crate::Actor;

impl StoredFile {
    /// Point the file at new bytes (already stored under `content.blob`),
    /// with the new name, type and size. The previous object is now
    /// unreferenced: the event names it so a handler removes it.
    pub fn replace(&mut self, by: &Actor, content: Content, now: OffsetDateTime) -> Vec<FileEvent> {
        let old_blob = self.content.blob;
        let blob = content.blob;
        self.content = content;
        self.updated_at = now;
        vec![FileEvent::Replaced(FileReplaced {
            file_id: self.id,
            replaced_by: by.id,
            old_blob_id: old_blob,
            blob_id: blob,
        })]
    }

    /// The fact that results from deleting this file. The repository
    /// removes the row and stores this event in the same transaction; a
    /// handler then removes the bytes.
    pub fn delete(&self, by: &Actor) -> Vec<FileEvent> {
        vec![FileEvent::Deleted(FileDeleted {
            file_id: self.id,
            owner_id: self.owner,
            deleted_by: by.id,
            blob_id: self.content.blob,
        })]
    }
}

#[cfg(test)]
mod tests {

    use super::*;
    use crate::{Role, UserId, file::FileId};

    fn person(role: Role) -> Actor {
        Actor {
            id: UserId::generate(),
            role,
        }
    }

    fn upload_by(owner: &Actor) -> StoredFile {
        let (file, _) = StoredFile::upload(
            FileId::generate(),
            owner,
            Content::example("a.txt", 1),
            OffsetDateTime::now_utc(),
        );
        file
    }

    #[test]
    fn replacing_points_at_the_new_bytes_and_names_the_old_ones() {
        let ana = person(Role::Member);
        let mut file = upload_by(&ana);
        let old = file.content().blob;
        let later = file.uploaded_at() + time::Duration::seconds(5);
        let new = Content::example("b.pdf", 2);
        let events = file.replace(&ana, new.clone(), later);
        assert_eq!(file.content(), &new);
        assert_eq!(file.updated_at(), later);
        assert_eq!(
            events,
            vec![FileEvent::Replaced(FileReplaced {
                file_id: file.id(),
                replaced_by: ana.id,
                old_blob_id: old,
                blob_id: new.blob,
            })]
        );
    }

    #[test]
    fn deleting_names_the_bytes_to_remove() {
        let ana = person(Role::Member);
        let admin = person(Role::Admin);
        let file = upload_by(&ana);
        assert_eq!(
            file.delete(&admin),
            vec![FileEvent::Deleted(FileDeleted {
                file_id: file.id(),
                owner_id: ana.id,
                deleted_by: admin.id,
                blob_id: file.content().blob,
            })]
        );
    }
}
