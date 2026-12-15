use domain::{
    UserId,
    file::{BlobId, FileId},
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
