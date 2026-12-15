//! The bytes of stored files: where each version lives in storage, and the
//! steps the file commands share to put them there or take them away.
use crate::storage::{FileStorage, ObjectKey, StorageError};
use bytes::Bytes;
use domain::file::{BlobId, ByteSize, Content, ContentType, FileError, FileId, FileName};

/// Where the bytes of one version of a file live. Made only from ids this
/// context generated: the name a person gave the file is never part of it.
/// Bare UUIDs, not the prefixed ids: the keys of stored objects never change.
pub fn blob_key(file: FileId, blob: BlobId) -> Result<ObjectKey, FileError> {
    ObjectKey::new([
        "files",
        &file.as_uuid().to_string(),
        &blob.as_uuid().to_string(),
    ])
    .map_err(FileError::infra)
}

pub(crate) fn storage_error(e: StorageError) -> FileError {
    FileError::infra(e)
}

/// Check what was uploaded, decide its type from the bytes and store them
/// under a new object. Returns the content to record and the key, so the
/// caller can remove the object if recording it fails.
pub(crate) async fn store(
    storage: &dyn FileStorage,
    file: FileId,
    name: FileName,
    bytes: Bytes,
) -> Result<(Content, ObjectKey), FileError> {
    let size = ByteSize::new(bytes.len() as u64)?;
    let content_type = ContentType::new(common::content::sniff(&bytes))?;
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
pub(crate) async fn discard(storage: &dyn FileStorage, key: &ObjectKey) {
    if let Err(e) = storage.delete(key).await {
        tracing::warn!(error = %e, key = key.as_str(), "could not remove an unrecorded upload");
    }
}
