//! Queries return data and change nothing. They return the read types of
//! `crate::dto` (public fields; not domain entities, not `OpenAPI` types)
//! from a read-model trait declared here, by its consumer, and implemented
//! by an adapter with whatever SQL is fastest.
mod current_user;
mod file_by_id;
mod file_content;
mod note_by_id;
mod visible_files;
mod visible_notes;

pub use current_user::{CurrentUser, CurrentUserHandler};
pub use file_by_id::{FileById, FileByIdHandler};
pub use file_content::{FileBytes, FileContent, FileContentHandler};
pub use note_by_id::{NoteById, NoteByIdHandler};
pub use visible_files::{VisibleFiles, VisibleFilesHandler};
pub use visible_notes::{VisibleNotes, VisibleNotesHandler};

use crate::dto::{FileView, NoteView};

use domain::{
    Actor,
    file::{FileError, FileId},
    note::{NoteError, NoteId},
};

#[async_trait::async_trait]
pub trait NoteReadModel: Send + Sync {
    /// The notes `actor` may see, most recently updated first (ties: newest
    /// id first). Authorization for collections is a filter in the query
    /// itself: own notes, or every note for an admin.
    async fn visible_to(&self, actor: &Actor) -> Result<Vec<NoteView>, NoteError>;

    /// `NotFound` if missing or not visible to `actor` (checked with the
    /// domain's `may_access` after loading).
    async fn by_id(&self, id: NoteId, actor: &Actor) -> Result<NoteView, NoteError>;
}

#[async_trait::async_trait]
pub trait FileReadModel: Send + Sync {
    /// The files `actor` may see, most recently changed first (ties: newest
    /// id first). Authorization for collections is a filter in the query
    /// itself: own files, or every file for an admin.
    async fn visible_to(&self, actor: &Actor) -> Result<Vec<FileView>, FileError>;

    /// `NotFound` if missing or not visible to `actor` (checked with the
    /// domain's `may_access` after loading).
    async fn by_id(&self, id: FileId, actor: &Actor) -> Result<FileView, FileError>;
}
