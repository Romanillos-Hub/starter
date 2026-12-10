use std::sync::Arc;

use bytes::Bytes;
use common::storage::FileStorage;

use super::FileReadModel;
use crate::blob::{blob_key, storage_error};
use crate::dto::FileView;
use domain::{
    Actor,
    file::{BlobId, FileError, FileId},
};

/// The bytes of a file, for someone who may see it. The access check is
/// the same as for its details: a signed link carries who it was made for,
/// so a file deleted (or no longer visible) since then is not served.
pub struct FileContent {
    pub file_id: FileId,
    pub actor: Actor,
}

pub struct FileBytes {
    pub file: FileView,
    pub bytes: Bytes,
}

pub struct FileContentHandler {
    read_model: Arc<dyn FileReadModel>,
    storage: Arc<dyn FileStorage>,
}

impl FileContentHandler {
    pub fn new(read_model: Arc<dyn FileReadModel>, storage: Arc<dyn FileStorage>) -> Self {
        Self {
            read_model,
            storage,
        }
    }

    #[tracing::instrument(name = "query.file_content", skip_all, err,
        fields(file_id = %q.file_id.as_uuid()))]
    pub async fn handle(&self, q: FileContent) -> Result<FileBytes, FileError> {
        let file = self.read_model.by_id(q.file_id, &q.actor).await?;
        let key = blob_key(q.file_id, BlobId::from_uuid(file.blob_id))?;
        // A record whose bytes are missing is a fault, not a "not found".
        let bytes = self.storage.get(&key).await.map_err(storage_error)?;
        Ok(FileBytes { file, bytes })
    }
}
