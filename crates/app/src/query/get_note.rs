use std::sync::Arc;

use super::NoteReadModel;
use crate::io::NoteView;
use domain::{
    Actor,
    note::{NoteError, NoteId},
};

pub struct GetNote {
    pub note_id: NoteId,
    pub actor: Actor,
}

pub struct GetNoteHandler {
    read_model: Arc<dyn NoteReadModel>,
}

impl GetNoteHandler {
    pub fn new(read_model: Arc<dyn NoteReadModel>) -> Self {
        Self { read_model }
    }

    #[tracing::instrument(name = "query.get_note", skip_all, err(level = "debug"),
        fields(note_id = %q.note_id))]
    pub async fn handle(&self, q: GetNote) -> Result<NoteView, NoteError> {
        self.read_model.by_id(q.note_id, &q.actor).await
    }
}
