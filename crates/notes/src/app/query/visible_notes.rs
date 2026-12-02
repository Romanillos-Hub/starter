use std::sync::Arc;

use super::{NoteView, NotesReadModel};
use crate::domain::{Actor, NoteError};

pub struct VisibleNotes {
    pub actor: Actor,
}

pub struct VisibleNotesHandler {
    read_model: Arc<dyn NotesReadModel>,
}

impl VisibleNotesHandler {
    pub fn new(read_model: Arc<dyn NotesReadModel>) -> Self {
        Self { read_model }
    }

    #[tracing::instrument(name = "query.visible_notes", skip_all, err)]
    pub async fn handle(&self, q: VisibleNotes) -> Result<Vec<NoteView>, NoteError> {
        self.read_model.visible_to(&q.actor).await
    }
}
