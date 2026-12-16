//! libSQL repository and read model (Bunny Database, libsql-server). The SQL
//! and the stored shapes are SQLite's (same migrations); the client is the
//! `libsql` crate over HTTP, through the one `libsql::Database` the server
//! opened at startup. A write is one interactive transaction: it
//! starts with `BEGIN IMMEDIATE` (SQLite's `SELECT ... FOR UPDATE`), and the
//! outbox insert rides in it with the file change, all or nothing.
use std::sync::Arc;

use async_trait::async_trait;
use libsql::{Connection, Transaction, TransactionBehavior, params};
use time::{
    OffsetDateTime, PrimitiveDateTime, format_description::BorrowedFormatItem,
    macros::format_description,
};
use tokio::sync::Notify;
use uuid::Uuid;

use app::{io::FileView, query::FileReadModel};
use common::{
    messaging::to_envelopes,
    paginate::{Cursor, Page, PageRequest},
};
use domain::{
    Actor, Role, UserId,
    file::{
        BlobId, ByteSize, Content, ContentType, DeleteFn, FileError, FileEvent, FileId, FileName,
        FileRepository, StoredFile, UpdateFn, can_access, may_access,
    },
};

pub struct FileLibsqlRepository {
    db: std::sync::Arc<libsql::Database>,
    /// Pinged after each commit so the outbox dispatcher runs immediately
    /// instead of waiting for its next poll.
    outbox_wake: Arc<Notify>,
}

/// Fixed width (always six fraction digits, always `Z`), so text order is
/// time order and `ORDER BY updated_at` is correct. Same format as SQLite.
const TIMESTAMP: &[BorrowedFormatItem<'static>] =
    format_description!("[year]-[month]-[day]T[hour]:[minute]:[second].[subsecond digits:6]Z");

fn to_text(t: OffsetDateTime) -> Result<String, FileError> {
    t.to_offset(time::UtcOffset::UTC)
        .format(TIMESTAMP)
        .map_err(FileError::infra)
}

fn from_text(s: &str) -> Result<OffsetDateTime, FileError> {
    Ok(PrimitiveDateTime::parse(s, TIMESTAMP)
        .map_err(FileError::infra)?
        .assume_utc())
}

fn blob(id: Uuid) -> Vec<u8> {
    id.as_bytes().to_vec()
}

fn size_to_db(size: ByteSize) -> Result<i64, FileError> {
    i64::try_from(size.get()).map_err(FileError::infra)
}

const SELECT: &str = "SELECT id, owner_id, name, content_type, size, blob_id, uploaded_at, \
                      updated_at FROM files";

/// Private storage shape; never leaves this module.
struct Row {
    id: Uuid,
    owner: Uuid,
    name: String,
    content_type: String,
    size: u64,
    blob: Uuid,
    uploaded_at: String,
    updated_at: String,
}

impl Row {
    fn read(row: &libsql::Row) -> Result<Self, FileError> {
        let uuid = |idx| -> Result<Uuid, FileError> {
            let bytes: Vec<u8> = row.get(idx).map_err(FileError::infra)?;
            Uuid::from_slice(&bytes).map_err(FileError::infra)
        };
        let text = |idx| -> Result<String, FileError> { row.get(idx).map_err(FileError::infra) };
        let size: i64 = row.get(4).map_err(FileError::infra)?;
        Ok(Self {
            id: uuid(0)?,
            owner: uuid(1)?,
            name: text(2)?,
            content_type: text(3)?,
            size: u64::try_from(size).map_err(FileError::infra)?,
            blob: uuid(5)?,
            uploaded_at: text(6)?,
            updated_at: text(7)?,
        })
    }

    fn into_domain(self) -> Result<StoredFile, FileError> {
        Ok(StoredFile::rehydrate(
            FileId::from_uuid(self.id),
            UserId::from_uuid(self.owner),
            Content {
                name: FileName::new(&self.name).map_err(FileError::infra)?,
                content_type: ContentType::new(&self.content_type)?,
                size: ByteSize::new(self.size).map_err(FileError::infra)?,
                blob: BlobId::from_uuid(self.blob),
            },
            from_text(&self.uploaded_at)?,
            from_text(&self.updated_at)?,
        ))
    }

    fn into_view(self) -> Result<FileView, FileError> {
        Ok(FileView {
            id: FileId::from_uuid(self.id),
            owner_id: UserId::from_uuid(self.owner),
            name: self.name,
            content_type: self.content_type,
            size: self.size,
            blob_id: BlobId::from_uuid(self.blob),
            uploaded_at: from_text(&self.uploaded_at)?,
            updated_at: from_text(&self.updated_at)?,
        })
    }
}

async fn fetch_one(conn: &Connection, id: FileId) -> Result<Option<Row>, FileError> {
    let mut rows = conn
        .query(&format!("{SELECT} WHERE id = ?1"), [blob(id.as_uuid())])
        .await
        .map_err(FileError::infra)?;
    match rows.next().await.map_err(FileError::infra)? {
        Some(row) => Row::read(&row).map(Some),
        None => Ok(None),
    }
}

async fn fetch_all(
    conn: &Connection,
    sql: &str,
    params: impl libsql::params::IntoParams,
) -> Result<Vec<Row>, FileError> {
    let mut rows = conn.query(sql, params).await.map_err(FileError::infra)?;
    let mut out = Vec::new();
    while let Some(row) = rows.next().await.map_err(FileError::infra)? {
        out.push(Row::read(&row)?);
    }
    Ok(out)
}

impl FileLibsqlRepository {
    pub fn new(db: std::sync::Arc<libsql::Database>, outbox_wake: Arc<Notify>) -> Self {
        Self { db, outbox_wake }
    }

    /// A connection for one operation: free, it shares the `Database`'s HTTP
    /// client (the `libsql-remote-pooled` fork).
    fn conn(&self) -> Result<Connection, FileError> {
        self.db.connect().map_err(FileError::infra)
    }

    async fn begin(&self) -> Result<Transaction, FileError> {
        // Take the single write lock up front. A deferred BEGIN reads first
        // and fails with SQLITE_BUSY when two writers race to upgrade.
        self.conn()?
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .await
            .map_err(FileError::infra)
    }

    /// Commit on `Ok`, roll back on `Err`. Explicit, because dropping a
    /// remote transaction only rolls back on a best-effort background task.
    async fn finish<T>(
        &self,
        tx: Transaction,
        result: Result<T, FileError>,
    ) -> Result<T, FileError> {
        match result {
            Ok(done) => {
                tx.commit().await.map_err(FileError::infra)?;
                self.outbox_wake.notify_waiters();
                Ok(done)
            }
            Err(e) => {
                let _ = tx.rollback().await;
                Err(e)
            }
        }
    }

    async fn load_for_write(
        tx: &Transaction,
        id: FileId,
        actor: &Actor,
    ) -> Result<StoredFile, FileError> {
        let file = fetch_one(tx, id)
            .await?
            .ok_or(FileError::NotFound)?
            .into_domain()?;
        can_access(actor, &file)?;
        Ok(file)
    }

    async fn append_outbox(tx: &Transaction, events: &[FileEvent]) -> Result<(), FileError> {
        for e in to_envelopes(events) {
            tx.execute(
                "INSERT INTO outbox (id, name, payload, correlation_id, traceparent)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    blob(e.id),
                    e.name,
                    e.payload.to_string(),
                    e.correlation_id,
                    e.traceparent
                ],
            )
            .await
            .map_err(FileError::infra)?;
        }
        Ok(())
    }

    async fn insert(
        tx: &Transaction,
        file: &StoredFile,
        events: &[FileEvent],
    ) -> Result<(), FileError> {
        let c = file.content();
        tx.execute(
            "INSERT INTO files
               (id, owner_id, name, content_type, size, blob_id, uploaded_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                blob(file.id().as_uuid()),
                blob(file.owner().as_uuid()),
                c.name.as_str(),
                c.content_type.as_str(),
                size_to_db(c.size)?,
                blob(c.blob.as_uuid()),
                to_text(file.uploaded_at())?,
                to_text(file.updated_at())?
            ],
        )
        .await
        .map_err(|e| {
            // Hrana reports SQLite's message; there is no typed code.
            if e.to_string().contains("UNIQUE constraint failed") {
                FileError::AlreadyExists
            } else {
                FileError::infra(e)
            }
        })?;
        Self::append_outbox(tx, events).await
    }

    async fn change(
        tx: &Transaction,
        id: FileId,
        actor: &Actor,
        f: UpdateFn<'_>,
    ) -> Result<StoredFile, FileError> {
        let mut file = Self::load_for_write(tx, id, actor).await?;
        let events = f(&mut file)?;
        let c = file.content();
        tx.execute(
            "UPDATE files SET name = ?1, content_type = ?2, size = ?3, blob_id = ?4,
               updated_at = ?5
             WHERE id = ?6",
            params![
                c.name.as_str(),
                c.content_type.as_str(),
                size_to_db(c.size)?,
                blob(c.blob.as_uuid()),
                to_text(file.updated_at())?,
                blob(id.as_uuid())
            ],
        )
        .await
        .map_err(FileError::infra)?;
        Self::append_outbox(tx, &events).await?;
        Ok(file)
    }

    async fn remove(
        tx: &Transaction,
        id: FileId,
        actor: &Actor,
        f: DeleteFn<'_>,
    ) -> Result<(), FileError> {
        let file = Self::load_for_write(tx, id, actor).await?;
        let events = f(&file)?;
        tx.execute("DELETE FROM files WHERE id = ?1", [blob(id.as_uuid())])
            .await
            .map_err(FileError::infra)?;
        Self::append_outbox(tx, &events).await
    }
}

#[async_trait]
impl FileRepository for FileLibsqlRepository {
    async fn add(&self, file: &StoredFile, events: &[FileEvent]) -> Result<(), FileError> {
        let tx = self.begin().await?;
        let result = Self::insert(&tx, file, events).await;
        self.finish(tx, result).await
    }

    async fn get(&self, id: FileId, actor: &Actor) -> Result<StoredFile, FileError> {
        let file = fetch_one(&self.conn()?, id)
            .await?
            .ok_or(FileError::NotFound)?
            .into_domain()?;
        can_access(actor, &file)?;
        Ok(file)
    }

    async fn update(
        &self,
        id: FileId,
        actor: &Actor,
        f: UpdateFn<'_>,
    ) -> Result<StoredFile, FileError> {
        let tx = self.begin().await?;
        let result = Self::change(&tx, id, actor, f).await;
        self.finish(tx, result).await
    }

    async fn delete(&self, id: FileId, actor: &Actor, f: DeleteFn<'_>) -> Result<(), FileError> {
        let tx = self.begin().await?;
        let result = Self::remove(&tx, id, actor, f).await;
        self.finish(tx, result).await
    }
}

/// Where a file is in the list: what `visible_to` orders by.
fn position(file: &FileView) -> Cursor {
    Cursor {
        at: file.updated_at,
        id: file.id.as_uuid(),
    }
}

#[async_trait]
impl FileReadModel for FileLibsqlRepository {
    async fn visible_to(
        &self,
        actor: &Actor,
        page: PageRequest,
    ) -> Result<Page<FileView>, FileError> {
        let conn = self.conn()?;
        let after = page.after();
        let (at, id, limit) = (to_text(after.at)?, blob(after.id), page.fetch());
        let rows = if actor.role == Role::Admin {
            fetch_all(
                &conn,
                &format!(
                    "{SELECT} WHERE (updated_at, id) < (?1, ?2)
                     ORDER BY updated_at DESC, id DESC LIMIT ?3"
                ),
                params![at, id, limit],
            )
            .await?
        } else {
            fetch_all(
                &conn,
                &format!(
                    "{SELECT} WHERE owner_id = ?1 AND (updated_at, id) < (?2, ?3)
                     ORDER BY updated_at DESC, id DESC LIMIT ?4"
                ),
                params![blob(actor.id.as_uuid()), at, id, limit],
            )
            .await?
        };
        let files = rows
            .into_iter()
            .map(Row::into_view)
            .collect::<Result<_, _>>()?;
        Ok(Page::from_fetched(page, files, position))
    }

    async fn by_id(&self, id: FileId, actor: &Actor) -> Result<FileView, FileError> {
        match fetch_one(&self.conn()?, id).await? {
            Some(row) if may_access(actor, UserId::from_uuid(row.owner)) => row.into_view(),
            _ => Err(FileError::NotFound),
        }
    }
}
