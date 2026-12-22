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

pub struct ReplaceFile {
    pub file_id: FileId,
    pub actor: Actor,
    pub name: FileName,
    pub bytes: Bytes,
}

pub struct ReplaceFileHandler {
    repo: Arc<dyn FileRepository>,
    storage: Arc<dyn FileStorage>,
    clock: Arc<dyn Clock>,
}

impl ReplaceFileHandler {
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

    /// The new bytes go to a NEW object, the record is switched to it in one
    /// transaction, and the old object is removed by an event handler
    /// (`FileReplaced`). Nobody can ever load a record whose bytes are gone.
    /// Answers the file as saved.
    #[tracing::instrument(name = "command.replace_file", skip_all, err(level = "debug"),
        fields(file_id = %cmd.file_id, size = cmd.bytes.len()))]
    pub async fn handle(&self, cmd: ReplaceFile) -> Result<StoredFile, FileError> {
        let ReplaceFile {
            file_id,
            actor,
            name,
            bytes,
        } = cmd;
        // Someone who may not see the file learns nothing and stores nothing.
        self.repo.get(file_id, &actor).await?;
        let (content, key) = store(&*self.storage, file_id, name, bytes).await?;
        let now = self.clock.now();
        let result = self
            .repo
            .update(
                file_id,
                &actor,
                Box::new(move |file| Ok(file.replace(&actor, content, now))),
            )
            .await;
        if result.is_err() {
            discard(&*self.storage, &key).await;
        }
        result
    }
}
