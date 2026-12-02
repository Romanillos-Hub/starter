//! Application layer: thin orchestration, one use case per file. If you can
//! tell from this code which database or transport is in use, something
//! leaked.
pub mod command;
pub mod query;

use std::sync::Arc;

use time::OffsetDateTime;

use crate::domain::NoteRepository;

/// Where "now" comes from, so tests can control it.
pub trait Clock: Send + Sync {
    /// UTC, truncated to whole microseconds: the precision both databases
    /// store, so a note reads back exactly as it was written.
    fn now(&self) -> OffsetDateTime;
}

/// Everything a port (HTTP, CLI, event handler) may call.
pub struct Application {
    pub commands: Commands,
    pub queries: Queries,
}

pub struct Commands {
    pub write_note: command::WriteNoteHandler,
    pub edit_note: command::EditNoteHandler,
    pub delete_note: command::DeleteNoteHandler,
}

pub struct Queries {
    pub visible_notes: query::VisibleNotesHandler,
    pub note_by_id: query::NoteByIdHandler,
}

impl Application {
    pub fn new(
        repo: Arc<dyn NoteRepository>,
        read_model: Arc<dyn query::NotesReadModel>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            commands: Commands {
                write_note: command::WriteNoteHandler::new(repo.clone(), clock.clone()),
                edit_note: command::EditNoteHandler::new(repo.clone(), clock),
                delete_note: command::DeleteNoteHandler::new(repo),
            },
            queries: Queries {
                visible_notes: query::VisibleNotesHandler::new(read_model.clone()),
                note_by_id: query::NoteByIdHandler::new(read_model),
            },
        }
    }
}
