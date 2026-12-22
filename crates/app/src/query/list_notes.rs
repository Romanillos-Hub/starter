use std::sync::Arc;

use super::NoteReadModel;
use crate::io::NoteView;
use common::paginate::{Page, PageRequest};
use domain::{Actor, note::NoteError};

pub struct ListNotes {
    pub actor: Actor,
    pub page: PageRequest,
}

pub struct ListNotesHandler {
    read_model: Arc<dyn NoteReadModel>,
}

impl ListNotesHandler {
    pub fn new(read_model: Arc<dyn NoteReadModel>) -> Self {
        Self { read_model }
    }

    #[tracing::instrument(name = "query.list_notes", skip_all, err(level = "debug"))]
    pub async fn handle(&self, q: ListNotes) -> Result<Page<NoteView>, NoteError> {
        self.read_model.visible_to(&q.actor, q.page).await
    }
}
