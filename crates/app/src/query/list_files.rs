use std::sync::Arc;

use super::FileReadModel;
use crate::io::FileView;
use common::paginate::{Page, PageRequest};
use domain::{Actor, file::FileError};

pub struct ListFiles {
    pub actor: Actor,
    pub page: PageRequest,
}

pub struct ListFilesHandler {
    read_model: Arc<dyn FileReadModel>,
}

impl ListFilesHandler {
    pub fn new(read_model: Arc<dyn FileReadModel>) -> Self {
        Self { read_model }
    }

    #[tracing::instrument(name = "query.list_files", skip_all, err(level = "debug"))]
    pub async fn handle(&self, q: ListFiles) -> Result<Page<FileView>, FileError> {
        self.read_model.visible_to(&q.actor, q.page).await
    }
}
