use std::sync::Arc;

use super::FileReadModel;
use crate::dto::FileView;
use domain::{Actor, file::FileError};

pub struct VisibleFiles {
    pub actor: Actor,
}

pub struct VisibleFilesHandler {
    read_model: Arc<dyn FileReadModel>,
}

impl VisibleFilesHandler {
    pub fn new(read_model: Arc<dyn FileReadModel>) -> Self {
        Self { read_model }
    }

    #[tracing::instrument(name = "query.visible_files", skip_all, err)]
    pub async fn handle(&self, q: VisibleFiles) -> Result<Vec<FileView>, FileError> {
        self.read_model.visible_to(&q.actor).await
    }
}
