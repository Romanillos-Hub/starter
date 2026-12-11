use time::OffsetDateTime;
use uuid::Uuid;

/// A stored file as the queries return it.
#[derive(Debug, Clone, PartialEq)]
pub struct FileView {
    pub id: Uuid,
    pub owner_id: Uuid,
    pub name: String,
    pub content_type: String,
    pub size: u64,
    /// Which stored object holds the bytes (for `GetFileContent`; not sent to
    /// clients).
    pub blob_id: Uuid,
    pub uploaded_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}
