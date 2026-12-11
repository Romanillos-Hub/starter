use app::query::GetNote;
use domain::note::{NoteError, NoteId};

use crate::memory_application::{MemoryApplication, admin, member};

#[tokio::test]
async fn the_owner_and_admins_see_it_and_nobody_else() {
    let m = MemoryApplication::new();
    let ana = member();
    let note_id = m.write_note(&ana, "Idea").await;
    let get = |actor| m.app.query.get_note.handle(GetNote { note_id, actor });
    assert_eq!(get(ana).await.unwrap().title, "Idea");
    assert!(get(admin()).await.is_ok());
    assert!(matches!(get(member()).await, Err(NoteError::NotFound)));
}

#[tokio::test]
async fn a_missing_note_is_not_found() {
    let m = MemoryApplication::new();
    let result = m
        .app
        .query
        .get_note
        .handle(GetNote {
            note_id: NoteId::generate(),
            actor: admin(),
        })
        .await;
    assert!(matches!(result, Err(NoteError::NotFound)));
}
