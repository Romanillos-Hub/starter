use std::sync::Arc;

use domain::{
    Actor,
    note::{NoteError, NoteId, NoteRepository},
};

pub struct DeleteNote {
    pub note_id: NoteId,
    pub actor: Actor,
}

pub struct DeleteNoteHandler {
    repo: Arc<dyn NoteRepository>,
}

impl DeleteNoteHandler {
    pub fn new(repo: Arc<dyn NoteRepository>) -> Self {
        Self { repo }
    }

    #[tracing::instrument(name = "command.delete_note", skip_all, err(level = "debug"),
        fields(note_id = %cmd.note_id))]
    pub async fn handle(&self, cmd: DeleteNote) -> Result<(), NoteError> {
        let actor = cmd.actor;
        self.repo
            .delete(
                cmd.note_id,
                &actor,
                Box::new(move |note| Ok(note.delete(&actor))),
            )
            .await
    }
}
