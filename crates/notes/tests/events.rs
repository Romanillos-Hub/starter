//! The outbox path end to end on a real SQLite file: a note's events are
//! stored with the change, the dispatcher delivers them to the event port,
//! and a delivered event is not delivered again.
use std::{path::Path, sync::Arc};

use kit::{
    db::{self, Db},
    messaging::RetryPolicy,
    outbox::{SqliteOutbox, dispatch_pending},
};
use notes::{
    adapters::{SystemClock, memory::MemoryNotes, sqlite::SqliteNotes},
    app::{
        Application,
        command::{DeleteNote, EditNote, WriteNote},
    },
    domain::{Actor, Body, NoteId, Role, Title, UserId},
    ports::events::LogNoteActivity,
};
use tokio::sync::Notify;
use uuid::Uuid;

#[tokio::test]
async fn note_events_reach_the_handler_once() {
    let dir = tempfile::tempdir().unwrap();
    let url = format!("sqlite:{}", dir.path().join("events.db").display());
    let db = db::connect(Some(&url), Path::new("unused")).await.unwrap();
    let Db::Sqlite(pool) = db else { unreachable!() };
    let repo = Arc::new(SqliteNotes::new(pool.clone(), Arc::new(Notify::new())));
    let app = Application::new(repo.clone(), repo, Arc::new(SystemClock));

    let actor = Actor {
        id: UserId::from_uuid(Uuid::now_v7()),
        role: Role::Member,
    };
    let note_id = NoteId::generate();
    let text = |t: &str| (Title::new(t).unwrap(), Body::new("").unwrap());
    let (title, body) = text("Uno");
    app.commands
        .write_note
        .handle(WriteNote {
            note_id,
            actor,
            title,
            body,
        })
        .await
        .unwrap();
    let (title, body) = text("Dos");
    app.commands
        .edit_note
        .handle(EditNote {
            note_id,
            actor,
            title,
            body,
        })
        .await
        .unwrap();
    app.commands
        .delete_note
        .handle(DeleteNote { note_id, actor })
        .await
        .unwrap();

    let outbox = SqliteOutbox(pool);
    let policy = RetryPolicy::default();
    assert_eq!(
        dispatch_pending(&outbox, &LogNoteActivity, &policy)
            .await
            .unwrap(),
        3
    );
    assert_eq!(
        dispatch_pending(&outbox, &LogNoteActivity, &policy)
            .await
            .unwrap(),
        0
    );
}

#[tokio::test]
async fn the_handler_accepts_every_note_event_twice() {
    use kit::messaging::EventHandler;
    let notes = MemoryNotes::default();
    let actor = Actor {
        id: UserId::from_uuid(Uuid::now_v7()),
        role: Role::Admin,
    };
    let (note, events) = notes::domain::Note::write(
        NoteId::generate(),
        &actor,
        Title::new("t").unwrap(),
        Body::new("").unwrap(),
        now(),
    );
    notes::domain::NoteRepository::add(&notes, &note, &events)
        .await
        .unwrap();
    for envelope in notes.outbox() {
        // Delivery is at-least-once: the same envelope twice must be fine.
        LogNoteActivity.handle(&envelope).await.unwrap();
        LogNoteActivity.handle(&envelope).await.unwrap();
    }
}

fn now() -> time::OffsetDateTime {
    notes::app::Clock::now(&SystemClock)
}
