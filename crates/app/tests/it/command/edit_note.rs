use app::{command::EditNote, io::NoteView, query::GetNote};
use domain::note::{Body, NoteError, NoteEvent, Title};

use crate::memory_application::{MemoryApplication, admin, member};

fn edit(note_id: domain::note::NoteId, actor: domain::Actor, title: &str) -> EditNote {
    EditNote {
        note_id,
        actor,
        title: Some(Title::new(title).unwrap()),
        body: Some(Body::new("Texto").unwrap()),
    }
}

#[tokio::test]
async fn the_owner_or_an_admin_edits_and_updated_at_moves() {
    let m = MemoryApplication::new();
    let ana = member();
    let note_id = m.write_note(&ana, "Idea").await;
    m.tick();
    m.app
        .command
        .edit_note
        .handle(edit(note_id, ana, "Nueva"))
        .await
        .unwrap();
    let saved = m
        .app
        .command
        .edit_note
        .handle(edit(note_id, admin(), "De admin"))
        .await
        .unwrap();
    let note = m
        .app
        .query
        .get_note
        .handle(GetNote {
            note_id,
            actor: ana,
        })
        .await
        .unwrap();
    assert_eq!(
        NoteView::from(&saved),
        note,
        "the answer is what a read finds"
    );
    assert_eq!(note.title, "De admin");
    assert!(note.updated_at > note.created_at);
    let names: Vec<_> = m.notes.outbox().into_iter().map(|e| e.name).collect();
    assert_eq!(
        names,
        [NoteEvent::WRITTEN, NoteEvent::EDITED, NoteEvent::EDITED]
    );
}

#[tokio::test]
async fn someone_else_cannot_edit_and_learns_nothing() {
    let m = MemoryApplication::new();
    let note_id = m.write_note(&member(), "Idea").await;
    let result = m
        .app
        .command
        .edit_note
        .handle(edit(note_id, member(), "Mía"))
        .await;
    assert!(matches!(result, Err(NoteError::NotFound)));
}
