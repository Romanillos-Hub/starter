//! How notes are stored: the trait every backend implements (adapter
//! crate), held to one contract suite.
use super::{Note, NoteError, NoteEvent, NoteId};
use crate::Actor;

/// Synchronous on purpose: it runs while the database transaction is open,
/// so it must not do I/O. Fetch what it needs before calling `update`.
pub type UpdateFn<'a> = Box<dyn FnOnce(&mut Note) -> Result<Vec<NoteEvent>, NoteError> + Send + 'a>;

/// Decides the events of a deletion, given the note about to be removed.
pub type DeleteFn<'a> = Box<dyn FnOnce(&Note) -> Result<Vec<NoteEvent>, NoteError> + Send + 'a>;

#[async_trait::async_trait]
pub trait NoteRepository: Send + Sync {
    /// Persist a new note and its events atomically. `AlreadyExists` if the
    /// id is taken (by anyone).
    async fn add(&self, note: &Note, events: &[NoteEvent]) -> Result<(), NoteError>;

    /// `NotFound` if missing or if `actor` may not access it.
    async fn get(&self, id: NoteId, actor: &Actor) -> Result<Note, NoteError>;

    /// In ONE transaction: lock + load, authorize, run `f`, save the note
    /// and append the returned events to the outbox. If `f` fails, nothing
    /// is written. Answers the note exactly as saved, so nobody reads it again.
    async fn update(&self, id: NoteId, actor: &Actor, f: UpdateFn<'_>) -> Result<Note, NoteError>;

    /// In ONE transaction: lock + load, authorize, run `f`, delete the row
    /// and append the returned events. Deleting is final: there is no
    /// soft-delete column to forget in a query.
    async fn delete(&self, id: NoteId, actor: &Actor, f: DeleteFn<'_>) -> Result<(), NoteError>;
}
