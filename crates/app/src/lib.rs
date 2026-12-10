//! Application layer: thin orchestration, one use case per file. If you can
//! tell from this code which database, storage or transport is in use,
//! something leaked.
//!
//! `Application` is a plain struct of handlers, no trait: ports are tested
//! with the real one built over the memory adapters.
pub mod command;
pub mod dto;
pub mod query;

use std::sync::Arc;

pub use common::clock::Clock;
use domain::note::NoteRepository;

/// Everything a port (HTTP, CLI, event handler) may call.
pub struct Application {
    pub command: Commands,
    pub query: Queries,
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

/// What the application is built over: the outputs the adapters provide.
pub struct Outputs {
    pub notes: Arc<dyn NoteRepository>,
    pub note_read: Arc<dyn query::NoteReadModel>,
    pub clock: Arc<dyn Clock>,
}

impl Application {
    pub fn new(out: Outputs) -> Self {
        let Outputs {
            notes,
            note_read,
            clock,
        } = out;
        Self {
            command: Commands {
                write_note: command::WriteNoteHandler::new(notes.clone(), clock.clone()),
                edit_note: command::EditNoteHandler::new(notes.clone(), clock),
                delete_note: command::DeleteNoteHandler::new(notes),
            },
            query: Queries {
                visible_notes: query::VisibleNotesHandler::new(note_read.clone()),
                note_by_id: query::NoteByIdHandler::new(note_read),
            },
        }
    }
}
