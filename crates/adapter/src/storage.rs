//! File storage: the implementations of `app::storage::FileStorage`, all on
//! `object_store`. S3 is to storage what SMTP is to email: one adapter for
//! every provider that speaks the protocol (configured with `S3_*`
//! variables; `AWS_*` variables are never read). A local folder is the
//! zero-setup default, like the SQLite file; memory is for tests. The
//! service picks one from the environment.
use bytes::Bytes;
use object_store::{ObjectStore, ObjectStoreExt, PutOptions, PutPayload, path::Path};

use app::storage::{BoxError, ObjectKey, StorageError};

mod storage_local;
mod storage_memory;
mod storage_s3;

pub use storage_local::StorageLocal;
pub use storage_memory::StorageMemory;
pub use storage_s3::{S3Config, StorageS3};

// What the three share: object_store does the work.

fn backend(e: impl Into<BoxError>) -> StorageError {
    StorageError::Backend(e.into())
}

fn map(e: object_store::Error) -> StorageError {
    match e {
        object_store::Error::NotFound { .. } => StorageError::NotFound,
        other => backend(other),
    }
}

fn path(key: &ObjectKey) -> Path {
    Path::from(key.as_str())
}

async fn put(
    store: &dyn ObjectStore,
    key: &ObjectKey,
    bytes: Bytes,
    options: PutOptions,
) -> Result<(), StorageError> {
    store
        .put_opts(&path(key), PutPayload::from(bytes), options)
        .await
        .map_err(map)?;
    Ok(())
}

async fn get(store: &dyn ObjectStore, key: &ObjectKey) -> Result<Bytes, StorageError> {
    let found = store.get(&path(key)).await.map_err(map)?;
    found.bytes().await.map_err(map)
}

/// Deleting what is not there is fine (retried deletes are harmless).
async fn delete(store: &dyn ObjectStore, key: &ObjectKey) -> Result<(), StorageError> {
    match store.delete(&path(key)).await.map_err(map) {
        Ok(()) | Err(StorageError::NotFound) => Ok(()),
        Err(e) => Err(e),
    }
}
