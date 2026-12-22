use std::sync::Arc;

use crate::Clock;
use domain::{
    Actor,
    note::{Body, Note, NoteError, NoteId, NoteRepository, Title},
};

pub struct EditNote {
    pub note_id: NoteId,
    pub actor: Actor,
    /// `None` leaves it as it is.
    pub title: Option<Title>,
    /// `None` leaves it as it is.
    pub body: Option<Body>,
}

pub struct EditNoteHandler {
    repo: Arc<dyn NoteRepository>,
    clock: Arc<dyn Clock>,
}

impl EditNoteHandler {
    pub fn new(repo: Arc<dyn NoteRepository>, clock: Arc<dyn Clock>) -> Self {
        Self { repo, clock }
    }

    /// Answers the note as saved.
    #[tracing::instrument(name = "command.edit_note", skip_all, err(level = "debug"),
        fields(note_id = %cmd.note_id))]
    pub async fn handle(&self, cmd: EditNote) -> Result<Note, NoteError> {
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
