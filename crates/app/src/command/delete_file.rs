use std::sync::Arc;

use domain::{
    Actor,
    file::{FileError, FileId, FileRepository},
};

pub struct DeleteFile {
    pub file_id: FileId,
    pub actor: Actor,
}

pub struct DeleteFileHandler {
    repo: Arc<dyn FileRepository>,
}

impl DeleteFileHandler {
    pub fn new(repo: Arc<dyn FileRepository>) -> Self {
        Self { repo }
    }

    /// The record goes now, with the `FileDeleted` event in the same
    /// transaction; the bytes go when the event handler runs (at least once,
    /// retried), so a storage hiccup never leaves a record without bytes.
    #[tracing::instrument(name = "command.delete_file", skip_all, err(level = "debug"),
        fields(file_id = %cmd.file_id))]
    pub async fn handle(&self, cmd: DeleteFile) -> Result<(), FileError> {
        let actor = cmd.actor;
        self.repo
            .delete(
                cmd.file_id,
                &actor,
                Box::new(move |file| Ok(file.delete(&actor))),
            )
            .await
    }
}
