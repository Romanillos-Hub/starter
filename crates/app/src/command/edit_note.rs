use std::sync::Arc;

use crate::Clock;
use domain::{
    Actor,
    note::{Body, NoteError, NoteId, NoteRepository, Title},
};

pub struct EditNote {
    pub note_id: NoteId,
    pub actor: Actor,
    pub title: Title,
    pub body: Body,
}

pub struct EditNoteHandler {
    repo: Arc<dyn NoteRepository>,
    clock: Arc<dyn Clock>,
}

impl EditNoteHandler {
    pub fn new(repo: Arc<dyn NoteRepository>, clock: Arc<dyn Clock>) -> Self {
        Self { repo, clock }
    }

    #[tracing::instrument(name = "command.edit_note", skip_all, err,
        fields(note_id = %cmd.note_id.as_uuid()))]
    pub async fn handle(&self, cmd: EditNote) -> Result<(), NoteError> {
        // Read the clock before the transaction: the closure does no I/O.
        let now = self.clock.now();
        let EditNote {
            note_id,
            actor,
            title,
            body,
        } = cmd;
        self.repo
            .update(
                note_id,
                &actor,
                Box::new(move |note| Ok(note.edit(&actor, title, body, now))),
            )
            .await
    }
}
