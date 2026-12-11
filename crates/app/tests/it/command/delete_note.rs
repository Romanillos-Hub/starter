use app::{command::DeleteNote, query::GetNote};
use domain::note::{NoteError, NoteEvent};

use crate::memory_application::{MemoryApplication, member};

#[tokio::test]
async fn the_owner_deletes_and_it_is_recorded() {
    let m = MemoryApplication::new();
    let ana = member();
    let note_id = m.write_note(&ana, "Idea").await;
    m.app
        .command
        .delete_note
        .handle(DeleteNote {
            note_id,
            actor: ana,
        })
        .await
        .unwrap();
    let gone = m
        .app
        .query
        .get_note
        .handle(GetNote {
            note_id,
            actor: ana,
        })
        .await;
    assert!(matches!(gone, Err(NoteError::NotFound)));
    let names: Vec<_> = m.notes.outbox().into_iter().map(|e| e.name).collect();
    assert_eq!(names, [NoteEvent::WRITTEN, NoteEvent::DELETED]);
}

#[tokio::test]
async fn someone_else_cannot_delete() {
    let m = MemoryApplication::new();
    let note_id = m.write_note(&member(), "Idea").await;
    let result = m
        .app
        .command
        .delete_note
        .handle(DeleteNote {
            note_id,
            actor: member(),
        })
        .await;
    assert!(matches!(result, Err(NoteError::NotFound)));
}
