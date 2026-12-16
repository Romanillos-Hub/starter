//! How file records are stored: the trait every backend implements
//! (adapter crate), held to one contract suite.
use super::{FileError, FileEvent, FileId, StoredFile};
use crate::Actor;

/// Synchronous on purpose: it runs while the database transaction is open,
/// so it must not do I/O. Store the bytes before calling `update`.
pub type UpdateFn<'a> =
    Box<dyn FnOnce(&mut StoredFile) -> Result<Vec<FileEvent>, FileError> + Send + 'a>;

/// Decides the events of a deletion, given the file about to be removed.
pub type DeleteFn<'a> =
    Box<dyn FnOnce(&StoredFile) -> Result<Vec<FileEvent>, FileError> + Send + 'a>;

#[async_trait::async_trait]
pub trait FileRepository: Send + Sync {
    /// Persist a new file and its events atomically. `AlreadyExists` if the
    /// id is taken (by anyone).
    async fn add(&self, file: &StoredFile, events: &[FileEvent]) -> Result<(), FileError>;

    /// `NotFound` if missing or if `actor` may not access it.
    async fn get(&self, id: FileId, actor: &Actor) -> Result<StoredFile, FileError>;

    /// In ONE transaction: lock + load, authorize, run `f`, save the file
    /// and append the returned events to the outbox. If `f` fails, nothing
    /// is written. Answers the file exactly as saved, so nobody reads it again.
    async fn update(
        &self,
        id: FileId,
        actor: &Actor,
        f: UpdateFn<'_>,
    ) -> Result<StoredFile, FileError>;

    /// In ONE transaction: lock + load, authorize, run `f`, delete the row
    /// and append the returned events.
    async fn delete(&self, id: FileId, actor: &Actor, f: DeleteFn<'_>) -> Result<(), FileError>;
}
