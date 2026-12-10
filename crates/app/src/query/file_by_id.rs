use std::sync::Arc;

use super::FileReadModel;
use crate::dto::FileView;
use domain::{
    Actor,
    file::{FileError, FileId},
};

pub struct FileById {
    pub file_id: FileId,
    pub actor: Actor,
}

pub struct FileByIdHandler {
    read_model: Arc<dyn FileReadModel>,
}

impl FileByIdHandler {
    pub fn new(read_model: Arc<dyn FileReadModel>) -> Self {
        Self { read_model }
    }

    #[tracing::instrument(name = "query.file_by_id", skip_all, err,
        fields(file_id = %q.file_id.as_uuid()))]
    pub async fn handle(&self, q: FileById) -> Result<FileView, FileError> {
        self.read_model.by_id(q.file_id, &q.actor).await
    }
}
