//! The adapters, for the backend `DATABASE_URL` chose: one match, one arm
//! per backend, each between `db:<backend>` markers (`scripts/prune.sh`).
use std::sync::Arc;

use app::query::{FileReadModel, NoteReadModel};
use common::{
    db::Db,
    outbox::{self, OutboxStore},
};
use domain::{
    file::FileRepository,
    identity::{RefreshStore, UserStore},
    note::NoteRepository,
};
use tokio::sync::Notify;

/// Every adapter, for the backend `DATABASE_URL` chose. One arm per backend,
/// each between `db:<backend>` markers (`scripts/prune.sh`).
pub struct Adapters {
    pub users: Arc<dyn UserStore>,
    pub refresh: Arc<dyn RefreshStore>,
    pub notes: Arc<dyn NoteRepository>,
    pub notes_read: Arc<dyn NoteReadModel>,
    pub files: Arc<dyn FileRepository>,
    pub files_read: Arc<dyn FileReadModel>,
    pub outbox: Arc<dyn OutboxStore>,
}

impl Adapters {
    pub fn new(db: &Db, wake: &Arc<Notify>) -> Self {
        match db {
            // db:sqlite:begin
            Db::Sqlite(pool) => {
                use adapter::file::FileSqliteRepository;
                use adapter::identity::IdentitySqliteStore;
                use adapter::note::NoteSqliteRepository;
                let identity = Arc::new(IdentitySqliteStore::new(pool.clone()));
                let notes = Arc::new(NoteSqliteRepository::new(pool.clone(), wake.clone()));
                let files = Arc::new(FileSqliteRepository::new(pool.clone(), wake.clone()));
                Self {
                    users: identity.clone(),
                    refresh: identity,
                    notes: notes.clone(),
                    notes_read: notes,
                    files: files.clone(),
                    files_read: files,
                    outbox: Arc::new(outbox::SqliteOutbox(pool.clone())),
                }
            }
            // db:sqlite:end
            // db:postgres:begin
            Db::Postgres(pool) => {
                use adapter::file::FilePostgresRepository;
                use adapter::identity::IdentityPostgresStore;
                use adapter::note::NotePostgresRepository;
                let identity = Arc::new(IdentityPostgresStore::new(pool.clone()));
                let notes = Arc::new(NotePostgresRepository::new(pool.clone(), wake.clone()));
                let files = Arc::new(FilePostgresRepository::new(pool.clone(), wake.clone()));
                Self {
                    users: identity.clone(),
                    refresh: identity,
                    notes: notes.clone(),
                    notes_read: notes,
                    files: files.clone(),
                    files_read: files,
                    outbox: Arc::new(outbox::PgOutbox(pool.clone())),
                }
            }
            // db:postgres:end
            // db:libsql:begin
            Db::Libsql(database) => {
                use adapter::file::FileLibsqlRepository;
                use adapter::identity::IdentityLibsqlStore;
                use adapter::note::NoteLibsqlRepository;
                // One Database (one HTTP client) for the whole app.
                let identity = Arc::new(IdentityLibsqlStore::new(database.clone()));
                let notes = Arc::new(NoteLibsqlRepository::new(database.clone(), wake.clone()));
                let files = Arc::new(FileLibsqlRepository::new(database.clone(), wake.clone()));
                Self {
                    users: identity.clone(),
                    refresh: identity,
                    notes: notes.clone(),
                    notes_read: notes,
                    files: files.clone(),
                    files_read: files,
                    outbox: Arc::new(outbox::LibsqlOutbox(database.clone())),
                }
            } // db:libsql:end
        }
    }
}
