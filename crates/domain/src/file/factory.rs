//! The two ways a `StoredFile` comes into existence: uploaded by someone,
//! or rehydrated from storage.
use time::OffsetDateTime;

use super::{Content, FileEvent, FileId, FileUploaded, StoredFile};
use crate::{Actor, UserId};

impl StoredFile {
    /// Business constructor: the uploader owns the file. Called once the
    /// bytes are already in storage under `content.blob`.
    pub fn upload(
        id: FileId,
        by: &Actor,
        content: Content,
        now: OffsetDateTime,
    ) -> (Self, Vec<FileEvent>) {
        let event = FileEvent::Uploaded(FileUploaded {
            file_id: id.as_uuid(),
            owner_id: by.id.as_uuid(),
            blob_id: content.blob.as_uuid(),
        });
        let file = Self {
            id,
            owner: by.id,
            content,
            uploaded_at: now,
            updated_at: now,
        };
        (file, vec![event])
    }

    /// Rehydration constructor, for repositories only. It trusts stored data
    /// and runs no business rules.
    pub fn rehydrate(
        id: FileId,
        owner: UserId,
        content: Content,
        uploaded_at: OffsetDateTime,
        updated_at: OffsetDateTime,
    ) -> Self {
        Self {
            id,
            owner,
            content,
            uploaded_at,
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
    fn uploading_makes_the_uploader_the_owner_and_records_it() {
        let ana = Actor {
            id: UserId::from_uuid(Uuid::now_v7()),
            role: Role::Member,
        };
        let at = OffsetDateTime::now_utc();
        let c = Content::example("acta.txt", 12);
        let (file, events) = StoredFile::upload(FileId::generate(), &ana, c.clone(), at);
        assert_eq!(file.owner(), ana.id);
        assert_eq!(file.content(), &c);
        assert_eq!((file.uploaded_at(), file.updated_at()), (at, at));
        assert_eq!(
            events,
            vec![FileEvent::Uploaded(FileUploaded {
                file_id: file.id().as_uuid(),
                owner_id: ana.id.as_uuid(),
                blob_id: c.blob.as_uuid(),
            })]
        );
    }
}
