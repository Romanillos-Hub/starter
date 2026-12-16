use domain::{
    UserId,
    file::{BlobId, FileId, StoredFile},
};
use time::OffsetDateTime;

/// A stored file as the queries return it.
#[derive(Debug, Clone, PartialEq)]
pub struct FileView {
    pub id: FileId,
    pub owner_id: UserId,
    pub name: String,
    pub content_type: String,
    pub size: u64,
    /// Which stored object holds the bytes (for `GetFileContent`; not sent to
    /// clients).
    pub blob_id: BlobId,
    pub uploaded_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

/// A file a command has just saved, as a query would return it.
impl From<&StoredFile> for FileView {
    fn from(file: &StoredFile) -> Self {
        let content = file.content();
        Self {
            id: file.id(),
            owner_id: file.owner(),
            name: content.name.as_str().to_owned(),
            content_type: content.content_type.as_str().to_owned(),
            size: content.size.get(),
            blob_id: content.blob,
            uploaded_at: file.uploaded_at(),
            updated_at: file.updated_at(),
        }
    }
}
