//! Queries return data and change nothing. They return dedicated read types
//! with public fields (not domain entities, not `OpenAPI` types) from a
//! read-model trait declared here, by its consumer, and implemented by an
//! adapter with whatever SQL is fastest.
mod file_by_id;
mod file_content;
mod visible_files;

pub use file_by_id::{FileById, FileByIdHandler};
pub use file_content::{FileBytes, FileContent, FileContentHandler};
pub use visible_files::{VisibleFiles, VisibleFilesHandler};

use time::OffsetDateTime;
use uuid::Uuid;

use crate::domain::{Actor, FileError, FileId};

#[derive(Debug, Clone, PartialEq)]
pub struct FileView {
    pub id: Uuid,
    pub owner_id: Uuid,
    pub name: String,
    pub content_type: String,
    pub size: u64,
    /// Which stored object holds the bytes (for `FileContent`; not sent to
    /// clients).
    pub blob_id: Uuid,
    pub uploaded_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

#[async_trait::async_trait]
pub trait FilesReadModel: Send + Sync {
    /// The files `actor` may see, most recently changed first (ties: newest
    /// id first). Authorization for collections is a filter in the query
    /// itself: own files, or every file for an admin.
    async fn visible_to(&self, actor: &Actor) -> Result<Vec<FileView>, FileError>;

    /// `NotFound` if missing or not visible to `actor` (checked with the
    /// domain's `may_access` after loading).
    async fn by_id(&self, id: FileId, actor: &Actor) -> Result<FileView, FileError>;
}
