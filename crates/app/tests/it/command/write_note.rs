use app::{command::WriteNote, io::NoteView, query::GetNote};
use domain::note::{Body, NoteError, NoteEvent, NoteId, Title};

use crate::memory_application::{MemoryApplication, member};

#[tokio::test]
async fn the_writer_owns_the_new_note_and_it_is_recorded() {
    let m = MemoryApplication::new();
    let ana = member();
    let note_id = NoteId::generate();
    let saved = m
        .app
        .command
        .write_note
        .handle(WriteNote {
            note_id,
            actor: ana,
            title: Title::new("Lista de la compra").unwrap(),
            body: Body::new("Pan").unwrap(),
        })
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
    assert_eq!(note.owner_id, ana.id);
    assert_eq!(note.title, "Lista de la compra");
    let names: Vec<_> = m.notes.outbox().into_iter().map(|e| e.name).collect();
    assert_eq!(names, [NoteEvent::WRITTEN]);
}

#[tokio::test]
async fn an_id_already_taken_is_refused() {
    let m = MemoryApplication::new();
    let ana = member();
    let note_id = m.write_note(&ana, "Primera").await;
    let again = m
        .app
        .command
        .write_note
        .handle(WriteNote {
            note_id,
            actor: member(),
            title: Title::new("Otra").unwrap(),
            body: Body::new("").unwrap(),
        })
        .await;
    assert!(matches!(again, Err(NoteError::AlreadyExists)));
}
