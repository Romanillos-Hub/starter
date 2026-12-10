//! Event port: handlers that react to events delivered by the outbox, one
//! per file. The server registers them with the dispatcher.
mod log_note_activity;

pub use log_note_activity::LogNoteActivity;
