use std::sync::Arc;

use super::{NoteReadModel, NoteView};
use domain::{
    Actor,
    note::{NoteError, NoteId},
};

pub struct NoteById {
    pub note_id: NoteId,
    pub actor: Actor,
}

pub struct NoteByIdHandler {
    read_model: Arc<dyn NoteReadModel>,
}

impl NoteByIdHandler {
    pub fn new(read_model: Arc<dyn NoteReadModel>) -> Self {
        Self { read_model }
    }

    #[tracing::instrument(name = "query.note_by_id", skip_all, err,
        fields(note_id = %q.note_id.as_uuid()))]
    pub async fn handle(&self, q: NoteById) -> Result<NoteView, NoteError> {
        self.read_model.by_id(q.note_id, &q.actor).await
    }
}
