use std::sync::Arc;

use common::storage::FileStorage;

use crate::{
    app::{blob_key, storage_error},
    domain::{BlobId, FileError, FileId},
};

/// Remove bytes that no record points at any more (after a replace or a
/// delete). Work done with no user: only the event port calls it.
pub struct RemoveBlob {
    pub file_id: FileId,
    pub blob: BlobId,
}

pub struct RemoveBlobHandler {
    storage: Arc<dyn FileStorage>,
}

impl RemoveBlobHandler {
    pub fn new(storage: Arc<dyn FileStorage>) -> Self {
        Self { storage }
    }

    /// Idempotent: removing what is already gone is not an error, so a
    /// redelivered event is harmless.
    #[tracing::instrument(name = "command.remove_blob", skip_all, err,
        fields(file_id = %cmd.file_id.as_uuid(), blob_id = %cmd.blob.as_uuid()))]
    pub async fn handle(&self, cmd: RemoveBlob) -> Result<(), FileError> {
        let key = blob_key(cmd.file_id, cmd.blob)?;
        self.storage.delete(&key).await.map_err(storage_error)
    }
}
