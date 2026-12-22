use std::sync::Arc;

use super::FileReadModel;
use crate::io::FileView;
use domain::{
    Actor,
    file::{FileError, FileId},
};

pub struct GetFile {
    pub file_id: FileId,
    pub actor: Actor,
}

pub struct GetFileHandler {
    read_model: Arc<dyn FileReadModel>,
}

impl GetFileHandler {
    pub fn new(read_model: Arc<dyn FileReadModel>) -> Self {
        Self { read_model }
    }

    #[tracing::instrument(name = "query.get_file", skip_all, err(level = "debug"),
        fields(file_id = %q.file_id))]
    pub async fn handle(&self, q: GetFile) -> Result<FileView, FileError> {
        self.read_model.by_id(q.file_id, &q.actor).await
    }
}
