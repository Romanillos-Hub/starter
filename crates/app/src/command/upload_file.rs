use std::sync::Arc;

use bytes::Bytes;
use common::storage::FileStorage;

use crate::{
    Clock,
    blob::{discard, store},
};
use domain::{
    Actor,
    file::{FileError, FileId, FileName, FileRepository, StoredFile},
};

pub struct UploadFile {
    /// Chosen by the client, so the port can answer 201 + Location without
    /// the command returning anything.
    pub file_id: FileId,
    pub actor: Actor,
    pub name: FileName,
    /// Already capped in size by the port.
    pub bytes: Bytes,
}

pub struct UploadFileHandler {
    repo: Arc<dyn FileRepository>,
    storage: Arc<dyn FileStorage>,
    clock: Arc<dyn Clock>,
}

impl UploadFileHandler {
    pub fn new(
        repo: Arc<dyn FileRepository>,
        storage: Arc<dyn FileStorage>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            repo,
            storage,
            clock,
        }
    }

    /// Bytes first, then the record: a crash in between leaves an orphaned
    /// object, never a record pointing at nothing.
    #[tracing::instrument(name = "command.upload_file", skip_all, err,
        fields(file_id = %cmd.file_id.as_uuid(), size = cmd.bytes.len()))]
    pub async fn handle(&self, cmd: UploadFile) -> Result<(), FileError> {
        let (content, key) = store(&*self.storage, cmd.file_id, cmd.name, cmd.bytes).await?;
        let (file, events) = StoredFile::upload(cmd.file_id, &cmd.actor, content, self.clock.now());
        if let Err(e) = self.repo.add(&file, &events).await {
            discard(&*self.storage, &key).await;
            return Err(e);
        }
        Ok(())
    }
}
