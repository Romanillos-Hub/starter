//! One contract suite for the note repository and read model, run against
//! every implementation (memory, SQLite, Postgres, libSQL). Postgres cases
//! run only when `TEST_POSTGRES_URL` is set, libSQL cases only when
//! `LIBSQL_TEST_URL` is (plus `LIBSQL_TEST_AUTH_TOKEN` for a server that
//! wants one); `just test` sets both.
//!
//! The Postgres and libSQL databases are shared by every test: assertions
//! only ever look at the test's own ids, never at counts of the whole table.
//!
//! Lines between `db:<backend>:begin` / `db:<backend>:end` markers belong to
//! one backend: `scripts/prune.sh` deletes the backends a project does
//! not keep.
use std::{any::Any, sync::Arc};

use adapter::note::NoteMemoryRepository;
use app::query::NoteReadModel;
use common::clock::truncate_to_micros;
use domain::{
    Actor, Role, UserId,
    note::{Body, Note, NoteError, NoteEvent, NoteId, NoteRepository, Title},
};
use time::{Duration, OffsetDateTime};
use tokio::sync::Notify;
use uuid::Uuid;

/// Where a backend's outbox can be read from, to check that events are
/// stored with the change that caused them.
enum Outbox {
    Memory(Arc<NoteMemoryRepository>),
    // db:sqlite:begin
    Sqlite(sqlx::SqlitePool),
    // db:sqlite:end
    // db:postgres:begin
    Postgres(sqlx::PgPool),
    // db:postgres:end
    // db:libsql:begin
    Libsql(std::sync::Arc<::libsql::Database>),
    // db:libsql:end
}

impl Outbox {
    async fn events_for(&self, note: NoteId) -> Vec<String> {
        let id = note.as_uuid().to_string();
        match self {
            Self::Memory(m) => m
                .outbox()
                .into_iter()
                .filter(|e| e.payload["note_id"] == id.as_str())
                .map(|e| e.name)
                .collect(),
            // db:sqlite:begin
            Self::Sqlite(pool) => sqlx::query_scalar(
                "SELECT name FROM outbox WHERE json_extract(payload, '$.note_id') = ? ORDER BY seq",
            )
            .bind(id)
            .fetch_all(pool)
            .await
            .unwrap(),
            // db:sqlite:end
            // db:postgres:begin
            Self::Postgres(pool) => sqlx::query_scalar(
                "SELECT name FROM outbox WHERE payload->>'note_id' = $1 ORDER BY seq",
            )
            .bind(id)
            .fetch_all(pool)
            .await
            .unwrap(),
            // db:postgres:end
            // db:libsql:begin
            Self::Libsql(db) => {
                let conn = db.connect().unwrap();
                let mut rows = conn
                    .query(
                        "SELECT name FROM outbox WHERE json_extract(payload, '$.note_id') = ?1 \
                         ORDER BY seq",
                        [id],
                    )
                    .await
                    .unwrap();
                let mut names = Vec::new();
                while let Some(row) = rows.next().await.unwrap() {
                    names.push(row.get(0).unwrap());
                }
                names
            } // db:libsql:end
        }
    }
}

struct Backend {
    repo: Arc<dyn NoteRepository>,
    read: Arc<dyn NoteReadModel>,
    outbox: Outbox,
    _guard: Box<dyn Any + Send>,
}

async fn memory() -> Option<Backend> {
    let notes = Arc::new(NoteMemoryRepository::default());
    Some(Backend {
        repo: notes.clone(),
        read: notes.clone(),
        outbox: Outbox::Memory(notes),
        _guard: Box::new(()),
    })
}

// db:sqlite:begin
async fn sqlite() -> Option<Backend> {
    let dir = tempfile::tempdir().unwrap();
    let pool = common::db::connect_sqlite_file(&dir.path().join("test.db"))
        .await
        .unwrap();
    let notes = Arc::new(adapter::note::NoteSqliteRepository::new(
        pool.clone(),
        Arc::new(Notify::new()),
    ));
    Some(Backend {
        repo: notes.clone(),
        read: notes,
        outbox: Outbox::Sqlite(pool),
        _guard: Box::new(dir),
    })
}
// db:sqlite:end

// db:postgres:begin
async fn postgres() -> Option<Backend> {
    let Ok(url) = std::env::var("TEST_POSTGRES_URL") else {
        eprintln!("TEST_POSTGRES_URL not set: skipping Postgres contract test");
        return None;
    };
    let pool = common::db::connect_postgres(&url).await.unwrap();
    let notes = Arc::new(adapter::note::NotePostgresRepository::new(
        pool.clone(),
        Arc::new(Notify::new()),
    ));
    Some(Backend {
        repo: notes.clone(),
        read: notes,
        outbox: Outbox::Postgres(pool),
        _guard: Box::new(()),
    })
}
// db:postgres:end

// db:libsql:begin
async fn libsql() -> Option<Backend> {
    let Ok(url) = std::env::var("LIBSQL_TEST_URL") else {
        eprintln!("LIBSQL_TEST_URL not set: skipping libSQL contract test");
        return None;
    };
    let token = std::env::var("LIBSQL_TEST_AUTH_TOKEN").ok();
    let db = common::db::connect_libsql(&url, token.as_deref())
        .await
        .unwrap();
    let notes = Arc::new(adapter::note::NoteLibsqlRepository::new(
        db.clone(),
        Arc::new(Notify::new()),
    ));
    Some(Backend {
        repo: notes.clone(),
        read: notes,
        outbox: Outbox::Libsql(db),
        _guard: Box::new(()),
    })
}
// db:libsql:end

// --- Helpers -----------------------------------------------------------------

fn person(role: Role) -> Actor {
    Actor {
        id: UserId::from_uuid(Uuid::now_v7()),
        role,
    }
}

fn t0() -> OffsetDateTime {
    truncate_to_micros(OffsetDateTime::now_utc())
}

fn new_note(owner: &Actor, title: &str, at: OffsetDateTime) -> (Note, Vec<NoteEvent>) {
    Note::write(
        NoteId::generate(),
        owner,
        Title::new(title).unwrap(),
        Body::new("cuerpo con ñ y emoji-free text").unwrap(),
        at,
    )
}

async fn added(b: &Backend, owner: &Actor, title: &str, at: OffsetDateTime) -> Note {
    let (note, events) = new_note(owner, title, at);
    b.repo.add(&note, &events).await.unwrap();
    note
}

fn edit_to(by: Actor, title: &'static str, at: OffsetDateTime) -> domain::note::UpdateFn<'static> {
    Box::new(move |note: &mut Note| {
        let body = note.body().clone();
        Ok(note.edit(&by, Title::new(title).unwrap(), body, at))
    })
}

// --- Cases -------------------------------------------------------------------

async fn add_then_get_round_trips_every_field(b: Backend) {
    let ana = person(Role::Member);
    let note = added(&b, &ana, "Lista de la compra", t0()).await;

    assert_eq!(b.repo.get(note.id(), &ana).await.unwrap(), note);
    let view = b.read.by_id(note.id(), &ana).await.unwrap();
    assert_eq!(view.id, note.id().as_uuid());
    assert_eq!(view.owner_id, ana.id.as_uuid());
    assert_eq!(view.title, "Lista de la compra");
    assert_eq!(view.body, note.body().as_str());
    assert_eq!(
        (view.created_at, view.updated_at),
        (note.created_at(), note.updated_at())
    );
    assert_eq!(
        b.outbox.events_for(note.id()).await,
        vec![NoteEvent::WRITTEN]
    );
}

async fn adding_the_same_id_twice_is_refused(b: Backend) {
    let ana = person(Role::Member);
    let note = added(&b, &ana, "Primera", t0()).await;
    let twin = Note::write(
        note.id(),
        &person(Role::Member),
        Title::new("Segunda").unwrap(),
        Body::new("").unwrap(),
        t0(),
    );
    assert!(matches!(
        b.repo.add(&twin.0, &twin.1).await,
        Err(NoteError::AlreadyExists)
    ));
    assert_eq!(b.repo.get(note.id(), &ana).await.unwrap(), note);
    assert_eq!(
        b.outbox.events_for(note.id()).await,
        vec![NoteEvent::WRITTEN],
        "the refused write stored no event"
    );
}

async fn a_missing_note_is_not_found(b: Backend) {
    let ana = person(Role::Admin);
    let id = NoteId::generate();
    assert!(matches!(
        b.repo.get(id, &ana).await,
        Err(NoteError::NotFound)
    ));
    assert!(matches!(
        b.read.by_id(id, &ana).await,
        Err(NoteError::NotFound)
    ));
    assert!(matches!(
        b.repo.update(id, &ana, edit_to(ana, "x", t0())).await,
        Err(NoteError::NotFound)
    ));
    assert!(matches!(
        b.repo
            .delete(id, &ana, Box::new(move |n| Ok(n.delete(&ana))))
            .await,
        Err(NoteError::NotFound)
    ));
}

async fn another_persons_note_is_not_found_but_an_admin_sees_it(b: Backend) {
    let ana = person(Role::Member);
    let bea = person(Role::Member);
    let note = added(&b, &ana, "Privada", t0()).await;

    assert!(matches!(
        b.repo.get(note.id(), &bea).await,
        Err(NoteError::NotFound)
    ));
    assert!(matches!(
        b.read.by_id(note.id(), &bea).await,
        Err(NoteError::NotFound)
    ));
    assert!(matches!(
        b.repo
            .update(note.id(), &bea, edit_to(bea, "Mía", t0()))
            .await,
        Err(NoteError::NotFound)
    ));
    assert!(matches!(
        b.repo
            .delete(note.id(), &bea, Box::new(move |n| Ok(n.delete(&bea))))
            .await,
        Err(NoteError::NotFound)
    ));
    assert_eq!(b.repo.get(note.id(), &ana).await.unwrap(), note);

    let admin = person(Role::Admin);
    assert_eq!(b.repo.get(note.id(), &admin).await.unwrap(), note);
    assert!(b.read.by_id(note.id(), &admin).await.is_ok());
    b.repo
        .update(note.id(), &admin, edit_to(admin, "Revisada", t0()))
        .await
        .unwrap();
    assert_eq!(
        b.repo.get(note.id(), &ana).await.unwrap().title().as_str(),
        "Revisada"
    );
}

async fn update_persists_and_stores_its_event(b: Backend) {
    let ana = person(Role::Member);
    let at = t0();
    let note = added(&b, &ana, "Borrador", at).await;
    let later = at + Duration::seconds(30);
    b.repo
        .update(note.id(), &ana, edit_to(ana, "Final", later))
        .await
        .unwrap();
    let stored = b.repo.get(note.id(), &ana).await.unwrap();
    assert_eq!(stored.title().as_str(), "Final");
    assert_eq!(stored.created_at(), at);
    assert_eq!(stored.updated_at(), later);
    assert_eq!(
        b.outbox.events_for(note.id()).await,
        vec![NoteEvent::WRITTEN, NoteEvent::EDITED]
    );
}

async fn a_failing_closure_changes_nothing(b: Backend) {
    let ana = person(Role::Member);
    let note = added(&b, &ana, "Intacta", t0()).await;
    let result = b
        .repo
        .update(
            note.id(),
            &ana,
            Box::new(move |n: &mut Note| {
                let _ = n.edit(
                    &ana,
                    Title::new("Cambiada").unwrap(),
                    Body::new("").unwrap(),
                    t0(),
                );
                Err(NoteError::TitleRequired)
            }),
        )
        .await;
    assert!(matches!(result, Err(NoteError::TitleRequired)));
    assert_eq!(b.repo.get(note.id(), &ana).await.unwrap(), note);
    assert_eq!(
        b.outbox.events_for(note.id()).await,
        vec![NoteEvent::WRITTEN]
    );

    let refused = b
        .repo
        .delete(note.id(), &ana, Box::new(|_| Err(NoteError::NotFound)))
        .await;
    assert!(refused.is_err());
    assert_eq!(b.repo.get(note.id(), &ana).await.unwrap(), note);
}

async fn delete_removes_the_note_and_stores_its_event(b: Backend) {
    let ana = person(Role::Member);
    let note = added(&b, &ana, "Para tirar", t0()).await;
    b.repo
        .delete(note.id(), &ana, Box::new(move |n| Ok(n.delete(&ana))))
        .await
        .unwrap();
    assert!(matches!(
        b.repo.get(note.id(), &ana).await,
        Err(NoteError::NotFound)
    ));
    assert!(
        !b.read
            .visible_to(&ana)
            .await
            .unwrap()
            .iter()
            .any(|v| v.id == note.id().as_uuid())
    );
    assert_eq!(
        b.outbox.events_for(note.id()).await,
        vec![NoteEvent::WRITTEN, NoteEvent::DELETED]
    );
    assert!(matches!(
        b.repo
            .delete(note.id(), &ana, Box::new(move |n| Ok(n.delete(&ana))))
            .await,
        Err(NoteError::NotFound)
    ));
}

async fn the_list_shows_own_notes_most_recently_updated_first(b: Backend) {
    let (ana, bea) = (person(Role::Member), person(Role::Member));
    let at = t0();
    let monday = added(&b, &ana, "Lunes", at).await;
    let tuesday = added(&b, &ana, "Martes", at + Duration::seconds(1)).await;
    let theirs = added(&b, &bea, "De Bea", at + Duration::seconds(2)).await;
    b.repo
        .update(
            monday.id(),
            &ana,
            edit_to(ana, "Lunes editado", at + Duration::seconds(3)),
        )
        .await
        .unwrap();

    let mine: Vec<Uuid> = b
        .read
        .visible_to(&ana)
        .await
        .unwrap()
        .into_iter()
        .map(|v| v.id)
        .collect();
    assert_eq!(mine, vec![monday.id().as_uuid(), tuesday.id().as_uuid()]);

    // An admin sees everyone's, in the same order (other tests' notes may
    // be interleaved on a shared database, so compare relative order only).
    let all: Vec<Uuid> = b
        .read
        .visible_to(&person(Role::Admin))
        .await
        .unwrap()
        .into_iter()
        .map(|v| v.id)
        .collect();
    let pos = |id: NoteId| all.iter().position(|x| *x == id.as_uuid()).unwrap();
    assert!(pos(monday.id()) < pos(theirs.id()));
    assert!(pos(theirs.id()) < pos(tuesday.id()));
}

/// Twenty concurrent read-modify-write edits of one note: if the lock
/// (`FOR UPDATE`, `BEGIN IMMEDIATE`, the mutex) were missing, some would
/// read the same old body and their changes would be lost.
async fn concurrent_edits_never_lose_an_update(b: Backend) {
    let ana = person(Role::Member);
    let note = added(&b, &ana, "Contador", t0()).await;
    let start = Arc::new(tokio::sync::Barrier::new(20));
    let mut tasks = tokio::task::JoinSet::new();
    for _ in 0..20 {
        let (repo, start, id) = (b.repo.clone(), start.clone(), note.id());
        tasks.spawn(async move {
            start.wait().await;
            repo.update(
                id,
                &ana,
                Box::new(move |n: &mut Note| {
                    let title = n.title().clone();
                    let body = Body::new(&format!("{}x", n.body().as_str())).unwrap();
                    Ok(n.edit(&ana, title, body, t0()))
                }),
            )
            .await
        });
    }
    for result in tasks.join_all().await {
        result.unwrap();
    }
    let body = b.repo.get(note.id(), &ana).await.unwrap().body().clone();
    assert!(
        body.as_str().ends_with(&"x".repeat(20)),
        "{:?}",
        body.as_str()
    );
    assert_eq!(body.as_str().len(), note.body().as_str().len() + 20);
}

macro_rules! contract_suite {
    ($backend:ident: $($case:ident),+ $(,)?) => {
        mod $backend {
            $(
                #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
                async fn $case() {
                    if let Some(backend) = super::$backend().await {
                        super::$case(backend).await;
                    }
                }
            )+
        }
    };
}

macro_rules! all_backends {
    ($($backend:ident),+) => {
        $(contract_suite!($backend:
            add_then_get_round_trips_every_field,
            adding_the_same_id_twice_is_refused,
            a_missing_note_is_not_found,
            another_persons_note_is_not_found_but_an_admin_sees_it,
            update_persists_and_stores_its_event,
            a_failing_closure_changes_nothing,
            delete_removes_the_note_and_stores_its_event,
            the_list_shows_own_notes_most_recently_updated_first,
            concurrent_edits_never_lose_an_update,
        );)+
    };
}

all_backends!(memory);
// db:sqlite:begin
all_backends!(sqlite);
// db:sqlite:end
// db:postgres:begin
all_backends!(postgres);
// db:postgres:end
// db:libsql:begin
all_backends!(libsql);
// db:libsql:end
