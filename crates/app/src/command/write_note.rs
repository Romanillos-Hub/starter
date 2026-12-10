use std::sync::Arc;

use crate::Clock;
use domain::{
    Actor,
    note::{Body, Note, NoteError, NoteId, NoteRepository, Title},
};

pub struct WriteNote {
    /// Chosen by the client, so the port can answer 201 + Location without
    /// the command returning anything.
    pub note_id: NoteId,
    pub actor: Actor,
    pub title: Title,
    pub body: Body,
}

pub struct WriteNoteHandler {
    repo: Arc<dyn NoteRepository>,
    clock: Arc<dyn Clock>,
}

impl WriteNoteHandler {
    pub fn new(repo: Arc<dyn NoteRepository>, clock: Arc<dyn Clock>) -> Self {
        Self { repo, clock }
    }

    #[tracing::instrument(name = "command.write_note", skip_all, err,
        fields(note_id = %cmd.note_id.as_uuid()))]
    pub async fn handle(&self, cmd: WriteNote) -> Result<(), NoteError> {
        let (note, events) = Note::write(
            cmd.note_id,
            &cmd.actor,
            cmd.title,
            cmd.body,
            self.clock.now(),
        );
        self.repo.add(&note, &events).await
    }
}
