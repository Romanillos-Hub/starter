//! The outbox path end to end on each real database: replacing and deleting
//! a file store their events with the change, the dispatcher delivers them
//! to the event port, and the port removes the bytes nothing points at.
//!
//! Postgres and libSQL share one database across tests (see
//! `repository_contract.rs`), so the handler gets a fresh name (a fresh
//! delivery history) per run; other tests' events reach it too, and
//! removing their (absent) objects from this test's storage is harmless.
//!
//! Lines between `db:<backend>:begin` / `db:<backend>:end` markers belong to
//! one backend: `script/prune.sh` deletes the backends a project does
//! not keep.
use std::sync::Arc;

use adapter::{activity::ActivityMemoryRepository, organization::OrganizationMemoryRepository};
use adapter::{note::NoteMemoryRepository, storage::StorageMemory};
use app::{
    Application, Outputs, blob_key,
    command::{DeleteFile, RemoveBlobHandler, ReplaceFile, UploadFile},
    query::FileReadModel,
    storage::{FileStorage, StorageError},
};
use bytes::Bytes;
use common::clock::SystemClock;
use common::{
    messaging::{Envelope, EventHandler, HandlerError, RetryPolicy},
    outbox::{OutboxStore, dispatch_pending},
};
use domain::{
    Actor, Role, UserId,
    file::{BlobId, FileId, FileName, FileRepository},
};
use port::event::RemoveUnusedContent;
use uuid::Uuid;

/// The real event port under a name of its own.
struct Named {
    name: &'static str,
    inner: RemoveUnusedContent,
}

#[async_trait::async_trait]
impl EventHandler for Named {
    fn name(&self) -> &'static str {
        self.name
    }
    fn events(&self) -> &'static [&'static str] {
        self.inner.events()
    }
    async fn handle(&self, envelope: &Envelope) -> Result<(), HandlerError> {
        self.inner.handle(envelope).await
    }
}

/// Is the object that held this version of the file still in storage?
async fn exists(storage: &dyn FileStorage, file: FileId, blob: BlobId) -> bool {
    match storage.get(&blob_key(file, blob).unwrap()).await {
        Ok(_) => true,
        Err(StorageError::NotFound) => false,
        Err(e) => panic!("{e}"),
    }
}

async fn unused_content_is_removed_after_delivery(
    repo: Arc<dyn FileRepository>,
    read: Arc<dyn FileReadModel>,
    outbox: &dyn OutboxStore,
) {
    let storage: Arc<dyn FileStorage> = Arc::new(StorageMemory::new());
    let app = Arc::new(Application::new(Outputs {
        notes: Arc::new(NoteMemoryRepository::default()),
        note_read: Arc::new(NoteMemoryRepository::default()),
        files: repo,
        file_read: read.clone(),
        organizations: Arc::<OrganizationMemoryRepository>::default(),
        organizations_read: Arc::<OrganizationMemoryRepository>::default(),
        activities: Arc::new(ActivityMemoryRepository::new(Arc::default())),
        activities_read: Arc::new(ActivityMemoryRepository::new(Arc::default())),
        storage: storage.clone(),
        clock: Arc::new(SystemClock),
        identity: crate::unused_identity(),
    }));
    let actor = Actor {
        id: UserId::generate(),
        role: Role::Member,
    };
    let file_id = FileId::generate();
    let name = |n: &str| FileName::new(n).unwrap();
    app.command
        .upload_file
        .handle(UploadFile {
            file_id,
            actor,
            name: name("uno.txt"),
            bytes: Bytes::from_static(b"uno"),
        })
        .await
        .unwrap();
    let first = read.by_id(file_id, &actor).await.unwrap().blob_id;
    app.command
        .replace_file
        .handle(ReplaceFile {
            file_id,
            actor,
            name: name("dos.txt"),
            bytes: Bytes::from_static(b"dos"),
        })
        .await
        .unwrap();
    let second = read.by_id(file_id, &actor).await.unwrap().blob_id;
    assert!(
        exists(&*storage, file_id, first).await,
        "removed only on delivery"
    );

    let handler = Named {
        name: Box::leak(format!("test.remove_unused_{}", Uuid::now_v7().simple()).into_boxed_str()),
        inner: RemoveUnusedContent::new(Arc::new(RemoveBlobHandler::new(storage.clone()))),
    };
    let policy = RetryPolicy::default();
    dispatch_pending(outbox, &handler, &policy).await.unwrap();
    assert!(!exists(&*storage, file_id, first).await);
    assert!(exists(&*storage, file_id, second).await);

    app.command
        .delete_file
        .handle(DeleteFile { file_id, actor })
        .await
        .unwrap();
    assert!(exists(&*storage, file_id, second).await);
    dispatch_pending(outbox, &handler, &policy).await.unwrap();
    assert!(!exists(&*storage, file_id, second).await);
    assert_eq!(
        dispatch_pending(outbox, &handler, &policy).await.unwrap(),
        0,
        "a delivered event is not delivered again"
    );
}

#[tokio::test]
async fn memory_unused_content_is_removed_and_redelivery_is_harmless() {
    let files = Arc::new(adapter::file::FileMemoryRepository::default());
    let storage: Arc<dyn FileStorage> = Arc::new(StorageMemory::new());
    let app = Arc::new(Application::new(Outputs {
        notes: Arc::new(NoteMemoryRepository::default()),
        note_read: Arc::new(NoteMemoryRepository::default()),
        files: files.clone(),
        file_read: files.clone(),
        organizations: Arc::<OrganizationMemoryRepository>::default(),
        organizations_read: Arc::<OrganizationMemoryRepository>::default(),
        activities: Arc::new(ActivityMemoryRepository::new(Arc::default())),
        activities_read: Arc::new(ActivityMemoryRepository::new(Arc::default())),
        storage: storage.clone(),
        clock: Arc::new(SystemClock),
        identity: crate::unused_identity(),
    }));
    let actor = Actor {
        id: UserId::generate(),
        role: Role::Admin,
    };
    let file_id = FileId::generate();
    app.command
        .upload_file
        .handle(UploadFile {
            file_id,
            actor,
            name: FileName::new("a.txt").unwrap(),
            bytes: Bytes::from_static(b"a"),
        })
        .await
        .unwrap();
    app.command
        .delete_file
        .handle(DeleteFile { file_id, actor })
        .await
        .unwrap();
    let handler = RemoveUnusedContent::new(Arc::new(RemoveBlobHandler::new(storage.clone())));
    for envelope in files.outbox() {
        if handler.events().contains(&envelope.name.as_str()) {
            // Delivery is at-least-once: the same envelope twice must be fine.
            handler.handle(&envelope).await.unwrap();
            handler.handle(&envelope).await.unwrap();
        }
    }
}

// db:sqlite:begin
#[tokio::test]
async fn sqlite_unused_content_is_removed_after_delivery() {
    let dir = tempfile::tempdir().unwrap();
    let pool = common::db::connect_sqlite_file(&dir.path().join("events.db"))
        .await
        .unwrap();
    let repo = Arc::new(adapter::file::FileSqliteRepository::new(
        pool.clone(),
        Arc::default(),
    ));
    let outbox = common::outbox::OutboxSqliteStore(pool);
    unused_content_is_removed_after_delivery(repo.clone(), repo, &outbox).await;
}
// db:sqlite:end

// db:postgres:begin
#[tokio::test]
async fn postgres_unused_content_is_removed_after_delivery() {
    let Ok(url) = std::env::var("TEST_POSTGRES_URL") else {
        eprintln!("TEST_POSTGRES_URL not set: skipping Postgres outbox test");
        return;
    };
    let pool = common::db::connect_postgres(&url).await.unwrap();
    let repo = Arc::new(adapter::file::FilePostgresRepository::new(
        pool.clone(),
        Arc::default(),
    ));
    let outbox = common::outbox::OutboxPostgresStore(pool);
    unused_content_is_removed_after_delivery(repo.clone(), repo, &outbox).await;
}
// db:postgres:end

// db:libsql:begin
#[tokio::test]
async fn libsql_unused_content_is_removed_after_delivery() {
    let Ok(url) = std::env::var("LIBSQL_TEST_URL") else {
        eprintln!("LIBSQL_TEST_URL not set: skipping libSQL outbox test");
        return;
    };
    let token = std::env::var("LIBSQL_TEST_AUTH_TOKEN").ok();
    let db = common::db::connect_libsql(&url, token.as_deref(), true)
        .await
        .unwrap();
    let repo = Arc::new(adapter::file::FileLibsqlRepository::new(
        db.clone(),
        Arc::default(),
    ));
    let outbox = common::outbox::OutboxLibsqlStore(db);
    unused_content_is_removed_after_delivery(repo.clone(), repo, &outbox).await;
}
// db:libsql:end
