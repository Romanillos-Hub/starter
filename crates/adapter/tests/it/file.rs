//! One contract suite for the file repository and read model, run against
//! every implementation (memory, SQLite, Postgres, libSQL). Postgres cases
//! run only when `TEST_POSTGRES_URL` is set, libSQL cases only when
//! `LIBSQL_TEST_URL` is (plus `LIBSQL_TEST_AUTH_TOKEN` for a server that
//! wants one); `just test` sets both.
//!
//! The Postgres and libSQL databases are shared by every test: assertions
//! only ever look at the test's own ids, never at counts of the whole table.
//!
//! Lines between `db:<backend>:begin` / `db:<backend>:end` markers belong to
//! one backend: `script/prune.sh` deletes the backends a project does
//! not keep.
use std::{any::Any, sync::Arc};

use adapter::file::FileMemoryRepository;
use app::query::FileReadModel;
use common::{
    clock::truncate_to_micros,
    paginate::{Cursor, PageRequest},
};
use domain::{
    Actor, Role, UserId,
    file::{
        BlobId, ByteSize, Content, ContentType, FileError, FileEvent, FileId, FileName,
        FileRepository, StoredFile, UpdateFn,
    },
};
use time::{Duration, OffsetDateTime};
use tokio::sync::Notify;

/// Where a backend's outbox can be read from, to check that events are
/// stored with the change that caused them.
enum Outbox {
    Memory(Arc<FileMemoryRepository>),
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
    async fn events_for(&self, file: FileId) -> Vec<String> {
        let id = file.to_string();
        match self {
            Self::Memory(m) => m
                .outbox()
                .into_iter()
                .filter(|e| e.payload["file_id"] == id.as_str())
                .map(|e| e.name)
                .collect(),
            // db:sqlite:begin
            Self::Sqlite(pool) => sqlx::query_scalar(
                "SELECT name FROM outbox WHERE json_extract(payload, '$.file_id') = ? ORDER BY seq",
            )
            .bind(id)
            .fetch_all(pool)
            .await
            .unwrap(),
            // db:sqlite:end
            // db:postgres:begin
            Self::Postgres(pool) => sqlx::query_scalar(
                "SELECT name FROM outbox WHERE payload->>'file_id' = $1 ORDER BY seq",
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
                        "SELECT name FROM outbox WHERE json_extract(payload, '$.file_id') = ?1 \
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
    repo: Arc<dyn FileRepository>,
    read: Arc<dyn FileReadModel>,
    outbox: Outbox,
    _guard: Box<dyn Any + Send>,
}

async fn memory() -> Option<Backend> {
    let files = Arc::new(FileMemoryRepository::default());
    Some(Backend {
        repo: files.clone(),
        read: files.clone(),
        outbox: Outbox::Memory(files),
        _guard: Box::new(()),
    })
}

// db:sqlite:begin
async fn sqlite() -> Option<Backend> {
    let dir = tempfile::tempdir().unwrap();
    let pool = common::db::connect_sqlite_file(&dir.path().join("test.db"))
        .await
        .unwrap();
    let files = Arc::new(adapter::file::FileSqliteRepository::new(
        pool.clone(),
        Arc::new(Notify::new()),
    ));
    Some(Backend {
        repo: files.clone(),
        read: files,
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
    let files = Arc::new(adapter::file::FilePostgresRepository::new(
        pool.clone(),
        Arc::new(Notify::new()),
    ));
    Some(Backend {
        repo: files.clone(),
        read: files,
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
    let db = common::db::connect_libsql(&url, token.as_deref(), true)
        .await
        .unwrap();
    let files = Arc::new(adapter::file::FileLibsqlRepository::new(
        db.clone(),
        Arc::new(Notify::new()),
    ));
    Some(Backend {
        repo: files.clone(),
        read: files,
        outbox: Outbox::Libsql(db),
        _guard: Box::new(()),
    })
}
// db:libsql:end

// --- Helpers -----------------------------------------------------------------

fn person(role: Role) -> Actor {
    Actor {
        id: UserId::generate(),
        role,
    }
}

fn t0() -> OffsetDateTime {
    truncate_to_micros(OffsetDateTime::now_utc())
}

fn content(name: &str, content_type: &str, size: u64) -> Content {
    Content {
        name: FileName::new(name).unwrap(),
        content_type: ContentType::new(content_type).unwrap(),
        size: ByteSize::new(size).unwrap(),
        blob: BlobId::generate(),
    }
}

async fn added(b: &Backend, owner: &Actor, name: &str, at: OffsetDateTime) -> StoredFile {
    let (file, events) = StoredFile::upload(
        FileId::generate(),
        owner,
        content(name, "text/plain; charset=utf-8", 42),
        at,
    );
    b.repo.add(&file, &events).await.unwrap();
    file
}

fn replace_with(by: Actor, name: &'static str, at: OffsetDateTime) -> UpdateFn<'static> {
    Box::new(move |file: &mut StoredFile| {
        Ok(file.replace(&by, content(name, "application/pdf", 7_000_000), at))
    })
}

/// Read `actor`'s whole list, `limit` at a time. Each cursor goes through its
/// text form, as it does between two requests.
async fn ids_by_page(b: &Backend, actor: &Actor, limit: u32) -> Vec<FileId> {
    let mut ids = Vec::new();
    let mut after: Option<Cursor> = None;
    loop {
        let request = PageRequest::new(Some(limit), after);
        let page = b.read.visible_to(actor, request).await.unwrap();
        ids.extend(page.items.iter().map(|file| file.id));
        let Some(next) = page.next else {
            return ids;
        };
        assert_eq!(page.items.len(), limit as usize, "only the last is short");
        assert_ne!(after, Some(next), "each page ends further on");
        after = Some(next.to_string().parse().unwrap());
    }
}

// --- Cases -------------------------------------------------------------------

async fn add_then_get_round_trips_every_field(b: Backend) {
    let ana = person(Role::Member);
    let file = added(&b, &ana, "informe año 2026.txt", t0()).await;

    assert_eq!(b.repo.get(file.id(), &ana).await.unwrap(), file);
    let view = b.read.by_id(file.id(), &ana).await.unwrap();
    assert_eq!(view.id, file.id());
    assert_eq!(view.owner_id, ana.id);
    assert_eq!(view.name, "informe año 2026.txt");
    assert_eq!(view.content_type, "text/plain; charset=utf-8");
    assert_eq!(view.size, 42);
    assert_eq!(view.blob_id, file.content().blob);
    assert_eq!(
        (view.uploaded_at, view.updated_at),
        (file.uploaded_at(), file.updated_at())
    );
    assert_eq!(
        b.outbox.events_for(file.id()).await,
        vec![FileEvent::UPLOADED]
    );
}

async fn adding_the_same_id_twice_is_refused(b: Backend) {
    let ana = person(Role::Member);
    let file = added(&b, &ana, "primero.txt", t0()).await;
    let twin = StoredFile::upload(
        file.id(),
        &person(Role::Member),
        content("segundo.txt", "text/plain; charset=utf-8", 1),
        t0(),
    );
    assert!(matches!(
        b.repo.add(&twin.0, &twin.1).await,
        Err(FileError::AlreadyExists)
    ));
    assert_eq!(b.repo.get(file.id(), &ana).await.unwrap(), file);
    assert_eq!(
        b.outbox.events_for(file.id()).await,
        vec![FileEvent::UPLOADED],
        "the refused upload stored no event"
    );
}

async fn a_missing_file_is_not_found(b: Backend) {
    let admin = person(Role::Admin);
    let id = FileId::generate();
    assert!(matches!(
        b.repo.get(id, &admin).await,
        Err(FileError::NotFound)
    ));
    assert!(matches!(
        b.read.by_id(id, &admin).await,
        Err(FileError::NotFound)
    ));
    assert!(matches!(
        b.repo
            .update(id, &admin, replace_with(admin, "x", t0()))
            .await,
        Err(FileError::NotFound)
    ));
    assert!(matches!(
        b.repo
            .delete(id, &admin, Box::new(move |f| Ok(f.delete(&admin))))
            .await,
        Err(FileError::NotFound)
    ));
}

async fn another_persons_file_is_not_found_but_an_admin_sees_it(b: Backend) {
    let ana = person(Role::Member);
    let bea = person(Role::Member);
    let file = added(&b, &ana, "privado.txt", t0()).await;

    assert!(matches!(
        b.repo.get(file.id(), &bea).await,
        Err(FileError::NotFound)
    ));
    assert!(matches!(
        b.read.by_id(file.id(), &bea).await,
        Err(FileError::NotFound)
    ));
    assert!(matches!(
        b.repo
            .update(file.id(), &bea, replace_with(bea, "mío.pdf", t0()))
            .await,
        Err(FileError::NotFound)
    ));
    assert!(matches!(
        b.repo
            .delete(file.id(), &bea, Box::new(move |f| Ok(f.delete(&bea))))
            .await,
        Err(FileError::NotFound)
    ));
    assert_eq!(b.repo.get(file.id(), &ana).await.unwrap(), file);

    let admin = person(Role::Admin);
    assert_eq!(b.repo.get(file.id(), &admin).await.unwrap(), file);
    assert!(b.read.by_id(file.id(), &admin).await.is_ok());
    b.repo
        .update(file.id(), &admin, replace_with(admin, "revisado.pdf", t0()))
        .await
        .unwrap();
    assert_eq!(
        b.repo
            .get(file.id(), &ana)
            .await
            .unwrap()
            .content()
            .name
            .as_str(),
        "revisado.pdf"
    );
}

async fn replace_persists_and_stores_its_event(b: Backend) {
    let ana = person(Role::Member);
    let at = t0();
    let file = added(&b, &ana, "borrador.txt", at).await;
    let later = at + Duration::seconds(30);
    let saved = b
        .repo
        .update(file.id(), &ana, replace_with(ana, "final.pdf", later))
        .await
        .unwrap();
    let stored = b.repo.get(file.id(), &ana).await.unwrap();
    assert_eq!(saved, stored, "the answer is what a read finds");
    assert_eq!(stored.content().name.as_str(), "final.pdf");
    assert_eq!(stored.content().content_type.as_str(), "application/pdf");
    assert_eq!(stored.content().size.get(), 7_000_000);
    assert_ne!(stored.content().blob, file.content().blob);
    assert_eq!(stored.uploaded_at(), at);
    assert_eq!(stored.updated_at(), later);
    assert_eq!(
        b.outbox.events_for(file.id()).await,
        vec![FileEvent::UPLOADED, FileEvent::REPLACED]
    );
}

async fn a_failing_closure_changes_nothing(b: Backend) {
    let ana = person(Role::Member);
    let file = added(&b, &ana, "intacto.txt", t0()).await;
    let result = b
        .repo
        .update(
            file.id(),
            &ana,
            Box::new(move |f: &mut StoredFile| {
                let _ = f.replace(&ana, content("cambiado.pdf", "application/pdf", 1), t0());
                Err(FileError::Empty)
            }),
        )
        .await;
    assert!(matches!(result, Err(FileError::Empty)));
    assert_eq!(b.repo.get(file.id(), &ana).await.unwrap(), file);
    assert_eq!(
        b.outbox.events_for(file.id()).await,
        vec![FileEvent::UPLOADED]
    );

    let refused = b
        .repo
        .delete(file.id(), &ana, Box::new(|_| Err(FileError::NotFound)))
        .await;
    assert!(refused.is_err());
    assert_eq!(b.repo.get(file.id(), &ana).await.unwrap(), file);
}

async fn delete_removes_the_file_and_stores_its_event(b: Backend) {
    let ana = person(Role::Member);
    let file = added(&b, &ana, "para tirar.txt", t0()).await;
    b.repo
        .delete(file.id(), &ana, Box::new(move |f| Ok(f.delete(&ana))))
        .await
        .unwrap();
    assert!(matches!(
        b.repo.get(file.id(), &ana).await,
        Err(FileError::NotFound)
    ));
    assert!(!ids_by_page(&b, &ana, 50).await.contains(&file.id()));
    assert_eq!(
        b.outbox.events_for(file.id()).await,
        vec![FileEvent::UPLOADED, FileEvent::DELETED]
    );
}

async fn the_list_shows_own_files_most_recently_changed_first(b: Backend) {
    let (ana, bea) = (person(Role::Member), person(Role::Member));
    let at = t0();
    let monday = added(&b, &ana, "lunes.txt", at).await;
    let tuesday = added(&b, &ana, "martes.txt", at + Duration::seconds(1)).await;
    let theirs = added(&b, &bea, "de bea.txt", at + Duration::seconds(2)).await;
    b.repo
        .update(
            monday.id(),
            &ana,
            replace_with(ana, "lunes.txt", at + Duration::seconds(3)),
        )
        .await
        .unwrap();

    let mine = ids_by_page(&b, &ana, 50).await;
    assert_eq!(mine, vec![monday.id(), tuesday.id()]);

    // An admin sees everyone's, in the same order (other tests' files may
    // be interleaved on a shared database, so compare relative order only).
    let all = ids_by_page(&b, &person(Role::Admin), 200).await;
    let pos = |id: FileId| all.iter().position(|x| *x == id).unwrap();
    assert!(pos(monday.id()) < pos(theirs.id()));
    assert!(pos(theirs.id()) < pos(tuesday.id()));
}

/// The comparison and the order must agree on the id as well as the time, to
/// the last microsecond: otherwise rows are skipped or repeated at the seams.
async fn walking_the_pages_yields_every_file_once_and_in_order(b: Backend) {
    let (ana, bea) = (person(Role::Member), person(Role::Member));
    let at = t0();
    let mut expected = Vec::new();
    // Three share each time, and the times are one microsecond apart.
    for n in 0..6 {
        let when = at + Duration::microseconds(n / 3);
        let file = added(&b, &ana, "De Ana.txt", when).await;
        expected.push((when, file.id()));
    }
    added(&b, &bea, "De Bea.txt", at).await;
    expected.sort_unstable_by(|a, b| b.cmp(a));
    let expected: Vec<FileId> = expected.into_iter().map(|(_, id)| id).collect();

    // 6 is exactly one full page: no empty page follows it.
    for limit in [1, 2, 4, 6, 50] {
        assert_eq!(ids_by_page(&b, &ana, limit).await, expected, "{limit}");
    }
    // An admin walks over everyone's (and other tests', on a shared database).
    let mut all = ids_by_page(&b, &person(Role::Admin), 7).await;
    all.retain(|id| expected.contains(id));
    assert_eq!(all, expected);
    assert_eq!(ids_by_page(&b, &person(Role::Member), 5).await, []);
}

/// What happens to files that change while someone is paging.
async fn a_cursor_outlives_changes_to_the_list(b: Backend) {
    let ana = person(Role::Member);
    let at = t0();
    let mut files = Vec::new();
    for n in 0..5 {
        files.push(
            added(&b, &ana, "Una.txt", at + Duration::seconds(n))
                .await
                .id(),
        );
    }
    files.reverse();
    let request = PageRequest::new(Some(2), None);
    let first = b.read.visible_to(&ana, request).await.unwrap();
    assert_eq!(first.items[1].id, files[1]);

    // The file the cursor was made from is deleted; one already shown and one
    // still to come are changed, so both are now at the top.
    b.repo
        .delete(files[1], &ana, Box::new(move |f| Ok(f.delete(&ana))))
        .await
        .unwrap();
    let later = at + Duration::seconds(60);
    for id in [files[0], files[3]] {
        b.repo
            .update(id, &ana, replace_with(ana, "cambiado.txt", later))
            .await
            .unwrap();
    }

    let request = PageRequest::new(Some(50), first.next);
    let rest = b.read.visible_to(&ana, request).await.unwrap();
    let rest: Vec<FileId> = rest.items.iter().map(|file| file.id).collect();
    assert_eq!(
        rest,
        [files[2], files[4]],
        "none twice, the moved one not seen"
    );
    let again = ids_by_page(&b, &ana, 50).await;
    assert!(
        again[..2].contains(&files[3]),
        "it is at the top of a new reading"
    );
}

/// Twenty concurrent read-modify-write replaces of one file: if the lock
/// (`FOR UPDATE`, `BEGIN IMMEDIATE`, the mutex) were missing, some would
/// read the same old name and their change would be lost.
async fn concurrent_replaces_never_lose_an_update(b: Backend) {
    let ana = person(Role::Member);
    let file = added(&b, &ana, "n", t0()).await;
    let start = Arc::new(tokio::sync::Barrier::new(20));
    let mut tasks = tokio::task::JoinSet::new();
    for _ in 0..20 {
        let (repo, start, id) = (b.repo.clone(), start.clone(), file.id());
        tasks.spawn(async move {
            start.wait().await;
            repo.update(
                id,
                &ana,
                Box::new(move |f: &mut StoredFile| {
                    let name = format!("{}x", f.content().name.as_str());
                    Ok(f.replace(&ana, content(&name, "text/plain; charset=utf-8", 1), t0()))
                }),
            )
            .await
        });
    }
    for result in tasks.join_all().await {
        result.unwrap();
    }
    let stored = b.repo.get(file.id(), &ana).await.unwrap();
    assert_eq!(
        stored.content().name.as_str(),
        format!("n{}", "x".repeat(20))
    );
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
            a_missing_file_is_not_found,
            another_persons_file_is_not_found_but_an_admin_sees_it,
            replace_persists_and_stores_its_event,
            a_failing_closure_changes_nothing,
            delete_removes_the_file_and_stores_its_event,
            the_list_shows_own_files_most_recently_changed_first,
            walking_the_pages_yields_every_file_once_and_in_order,
            a_cursor_outlives_changes_to_the_list,
            concurrent_replaces_never_lose_an_update,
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
