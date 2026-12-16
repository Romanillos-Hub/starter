//! Queries return data and change nothing. They return the read types of
//! `crate::io` (public fields; not domain entities, not `OpenAPI` types)
//! from a read-model trait declared here, by its consumer, and implemented
//! by an adapter with whatever SQL is fastest.
mod get_file;
mod get_file_content;
mod get_me;
mod get_note;
mod list_files;
mod list_notes;

pub use get_file::{GetFile, GetFileHandler};
pub use get_file_content::{GetFileContent, GetFileContentHandler};
pub use get_me::{GetMe, GetMeHandler};
pub use get_note::{GetNote, GetNoteHandler};
pub use list_files::{ListFiles, ListFilesHandler};
pub use list_notes::{ListNotes, ListNotesHandler};

use crate::io::{FileView, NoteView};

use common::paginate::{Page, PageRequest};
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
    /// One page: the ones after `page.after()`.
    async fn visible_to(
        &self,
        actor: &Actor,
        page: PageRequest,
    ) -> Result<Page<NoteView>, NoteError>;

    /// `NotFound` if missing or not visible to `actor` (checked with the
    /// domain's `may_access` after loading).
    async fn by_id(&self, id: NoteId, actor: &Actor) -> Result<NoteView, NoteError>;
}

#[async_trait::async_trait]
pub trait FileReadModel: Send + Sync {
    /// The files `actor` may see, most recently changed first (ties: newest
    /// id first). Authorization for collections is a filter in the query
    /// itself: own files, or every file for an admin.
    /// One page: the ones after `page.after()`.
    async fn visible_to(
        &self,
        actor: &Actor,
        page: PageRequest,
    ) -> Result<Page<FileView>, FileError>;

    /// `NotFound` if missing or not visible to `actor` (checked with the
    /// domain's `may_access` after loading).
    async fn by_id(&self, id: FileId, actor: &Actor) -> Result<FileView, FileError>;
}
