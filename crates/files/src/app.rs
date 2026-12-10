//! Application layer: thin orchestration, one use case per file. If you can
//! tell from this code which database, storage or transport is in use,
//! something leaked.
pub mod command;
pub mod query;

use std::sync::Arc;

use bytes::Bytes;
use kit::storage::{FileStorage, ObjectKey, StorageError};
use time::OffsetDateTime;

use crate::domain::{
    BlobId, ByteSize, Content, ContentType, FileError, FileId, FileName, FileRepository,
};

/// Where "now" comes from, so tests can control it.
pub trait Clock: Send + Sync {
    /// UTC, truncated to whole microseconds: the precision every database
    /// stores, so a file reads back exactly as it was written.
    fn now(&self) -> OffsetDateTime;
}

/// Everything a port (HTTP, CLI, event handler) may call.
pub struct Application {
    pub commands: Commands,
    pub queries: Queries,
}

pub struct Commands {
    pub upload_file: command::UploadFileHandler,
    pub replace_file: command::ReplaceFileHandler,
    pub delete_file: command::DeleteFileHandler,
    /// For the event port: removes bytes nothing points at any more.
    pub remove_blob: command::RemoveBlobHandler,
}

pub struct Queries {
    pub visible_files: query::VisibleFilesHandler,
    pub file_by_id: query::FileByIdHandler,
    pub file_content: query::FileContentHandler,
}

impl Application {
    pub fn new(
        repo: Arc<dyn FileRepository>,
        read_model: Arc<dyn query::FilesReadModel>,
        storage: Arc<dyn FileStorage>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            commands: Commands {
                upload_file: command::UploadFileHandler::new(
                    repo.clone(),
                    storage.clone(),
                    clock.clone(),
                ),
                replace_file: command::ReplaceFileHandler::new(
                    repo.clone(),
                    storage.clone(),
                    clock,
                ),
                delete_file: command::DeleteFileHandler::new(repo),
                remove_blob: command::RemoveBlobHandler::new(storage.clone()),
            },
            queries: Queries {
                visible_files: query::VisibleFilesHandler::new(read_model.clone()),
                file_by_id: query::FileByIdHandler::new(read_model.clone()),
                file_content: query::FileContentHandler::new(read_model, storage),
            },
        }
    }
}

/// Where the bytes of one version of a file live. Made only from ids this
/// context generated: the name a person gave the file is never part of it.
pub fn blob_key(file: FileId, blob: BlobId) -> Result<ObjectKey, FileError> {
    ObjectKey::new([
        "files",
        &file.as_uuid().to_string(),
        &blob.as_uuid().to_string(),
    ])
    .map_err(FileError::infra)
}

fn storage_error(e: StorageError) -> FileError {
    FileError::infra(e)
}

/// Check what was uploaded, decide its type from the bytes and store them
/// under a new object. Returns the content to record and the key, so the
/// caller can remove the object if recording it fails.
async fn store(
    storage: &dyn FileStorage,
    file: FileId,
    name: FileName,
    bytes: Bytes,
) -> Result<(Content, ObjectKey), FileError> {
    let size = ByteSize::new(bytes.len() as u64)?;
    let content_type = ContentType::new(kit::files::sniff(&bytes))?;
    let blob = BlobId::generate();
    let key = blob_key(file, blob)?;
    storage
        .put(&key, bytes, content_type.as_str())
        .await
        .map_err(storage_error)?;
    Ok((
        Content {
            name,
            content_type,
            size,
            blob,
        },
        key,
    ))
}

/// Recording failed after the bytes were stored: remove them again. Best
/// effort; if this fails too, an orphaned object is left behind, never a
/// record without bytes.
async fn discard(storage: &dyn FileStorage, key: &ObjectKey) {
    if let Err(e) = storage.delete(key).await {
        tracing::warn!(error = %e, key = key.as_str(), "could not remove an unrecorded upload");
    }
}
