//! The outbox path end to end on each real database: a note's events are
//! stored with the change, the dispatcher delivers them to the event port,
//! and a delivered event is not delivered again.
//!
//! Postgres and libSQL share one database across tests (see
//! `repository_contract.rs`), so the handler counts only its own note's
//! events and has a fresh name (a fresh delivery history) per run.
//!
//! Lines between `db:<backend>:begin` / `db:<backend>:end` markers belong to
//! one backend: `script/prune.sh` deletes the backends a project does
//! not keep.
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use adapter::{activity::ActivityMemoryRepository, organization::OrganizationMemoryRepository};
use adapter::{file::FileMemoryRepository, note::NoteMemoryRepository, storage::StorageMemory};
use app::{
    Application, Outputs,
    command::{DeleteNote, EditNote, WriteNote},
    query::NoteReadModel,
};
use common::clock::{Clock, SystemClock};
use common::{
    messaging::{Envelope, EventHandler, HandlerError, RetryPolicy},
    outbox::{OutboxStore, dispatch_pending},
};
use domain::{
    Actor, Role, UserId,
    note::{Body, NoteId, NoteRepository, Title},
};
use port::event::LogNoteActivity;
use uuid::Uuid;

/// The real event port, counting the deliveries that belong to one note.
struct OwnNote {
    name: &'static str,
    note: String,
    delivered: AtomicUsize,
}

#[async_trait::async_trait]
impl EventHandler for OwnNote {
    fn name(&self) -> &'static str {
        self.name
    }
    fn events(&self) -> &'static [&'static str] {
        LogNoteActivity.events()
    }
    async fn handle(&self, envelope: &Envelope) -> Result<(), HandlerError> {
        LogNoteActivity.handle(envelope).await?;
        if envelope.payload["note_id"] == self.note.as_str() {
            self.delivered.fetch_add(1, Ordering::SeqCst);
        }
        Ok(())
    }
}

async fn note_events_reach_the_handler_once(
    repo: Arc<dyn NoteRepository>,
    read: Arc<dyn NoteReadModel>,
    outbox: &dyn OutboxStore,
) {
    let app = Application::new(Outputs {
        notes: repo,
        note_read: read,
        files: Arc::new(FileMemoryRepository::default()),
        file_read: Arc::new(FileMemoryRepository::default()),
        organizations: Arc::<OrganizationMemoryRepository>::default(),
        organizations_read: Arc::<OrganizationMemoryRepository>::default(),
        activities: Arc::new(ActivityMemoryRepository::new(Arc::default())),
        activities_read: Arc::new(ActivityMemoryRepository::new(Arc::default())),
        storage: Arc::new(StorageMemory::new()),
        clock: Arc::new(SystemClock),
        identity: crate::unused_identity(),
    });
    let actor = Actor {
        id: UserId::generate(),
        role: Role::Member,
    };
    let note_id = NoteId::generate();
    let text = |t: &str| (Title::new(t).unwrap(), Body::new("").unwrap());
    let (title, body) = text("Uno");
    app.command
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
    app.command
        .edit_note
        .handle(EditNote {
            note_id,
            actor,
            title: Some(title),
            body: Some(body),
        })
        .await
        .unwrap();
    app.command
        .delete_note
        .handle(DeleteNote { note_id, actor })
        .await
        .unwrap();

    let handler = OwnNote {
        name: Box::leak(format!("test.own_note_{}", Uuid::now_v7().simple()).into_boxed_str()),
        note: note_id.to_string(),
        delivered: AtomicUsize::new(0),
    };
    let policy = RetryPolicy::default();
    dispatch_pending(outbox, &handler, &policy).await.unwrap();
    assert_eq!(handler.delivered.load(Ordering::SeqCst), 3);
    assert_eq!(
        dispatch_pending(outbox, &handler, &policy).await.unwrap(),
        0
    );
}

// db:sqlite:begin
#[tokio::test]
async fn sqlite_note_events_reach_the_handler_once() {
    let dir = tempfile::tempdir().unwrap();
    let pool = common::db::connect_sqlite_file(&dir.path().join("events.db"))
        .await
        .unwrap();
    let repo = Arc::new(adapter::note::NoteSqliteRepository::new(
        pool.clone(),
        Arc::default(),
    ));
    let outbox = common::outbox::OutboxSqliteStore(pool);
    note_events_reach_the_handler_once(repo.clone(), repo, &outbox).await;
}
// db:sqlite:end

// db:postgres:begin
#[tokio::test]
async fn postgres_note_events_reach_the_handler_once() {
    let Ok(url) = std::env::var("TEST_POSTGRES_URL") else {
        eprintln!("TEST_POSTGRES_URL not set: skipping Postgres outbox test");
        return;
    };
    let pool = common::db::connect_postgres(&url).await.unwrap();
    let repo = Arc::new(adapter::note::NotePostgresRepository::new(
        pool.clone(),
        Arc::default(),
    ));
    let outbox = common::outbox::OutboxPostgresStore(pool);
    note_events_reach_the_handler_once(repo.clone(), repo, &outbox).await;
}
// db:postgres:end

// db:libsql:begin
#[tokio::test]
async fn libsql_note_events_reach_the_handler_once() {
    let Ok(url) = std::env::var("LIBSQL_TEST_URL") else {
        eprintln!("LIBSQL_TEST_URL not set: skipping libSQL outbox test");
        return;
    };
    let token = std::env::var("LIBSQL_TEST_AUTH_TOKEN").ok();
    let db = common::db::connect_libsql(&url, token.as_deref(), true)
        .await
        .unwrap();
    let repo = Arc::new(adapter::note::NoteLibsqlRepository::new(
        db.clone(),
        Arc::default(),
    ));
    let outbox = common::outbox::OutboxLibsqlStore(db);
    note_events_reach_the_handler_once(repo.clone(), repo, &outbox).await;
}
// db:libsql:end

#[tokio::test]
async fn the_handler_accepts_every_note_event_twice() {
    use common::messaging::EventHandler;
    let notes = NoteMemoryRepository::default();
    let actor = Actor {
        id: UserId::generate(),
        role: Role::Admin,
    };
    let (note, events) = domain::note::Note::write(
        NoteId::generate(),
        &actor,
        Title::new("t").unwrap(),
        Body::new("").unwrap(),
        now(),
    );
    NoteRepository::add(&notes, &note, &events).await.unwrap();
    for envelope in notes.outbox() {
        // Delivery is at-least-once: the same envelope twice must be fine.
        LogNoteActivity.handle(&envelope).await.unwrap();
        LogNoteActivity.handle(&envelope).await.unwrap();
    }
}

fn now() -> time::OffsetDateTime {
    SystemClock.now()
}
