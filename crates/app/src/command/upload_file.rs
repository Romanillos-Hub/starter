use std::sync::Arc;

use crate::storage::FileStorage;
use bytes::Bytes;

use crate::{
    Clock,
    blob::{discard, store},
};
use domain::{
    Actor,
    file::{FileError, FileId, FileName, FileRepository, StoredFile},
};

pub struct UploadFile {
    /// Chosen by the client, so sending the same request twice cannot store
    /// two files.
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
    /// object, never a record pointing at nothing. Answers the file as saved.
    #[tracing::instrument(name = "command.upload_file", skip_all, err(level = "debug"),
        fields(file_id = %cmd.file_id, size = cmd.bytes.len()))]
    pub async fn handle(&self, cmd: UploadFile) -> Result<StoredFile, FileError> {
        let (content, key) = store(&*self.storage, cmd.file_id, cmd.name, cmd.bytes).await?;
        let (file, events) = StoredFile::upload(cmd.file_id, &cmd.actor, content, self.clock.now());
        if let Err(e) = self.repo.add(&file, &events).await {
            discard(&*self.storage, &key).await;
            return Err(e);
        }
        Ok(file)
    }
}
