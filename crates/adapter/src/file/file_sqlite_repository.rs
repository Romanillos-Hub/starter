//! SQLite repository and read model. `BEGIN IMMEDIATE` is SQLite's
//! `SELECT ... FOR UPDATE`; timestamps are fixed-width RFC 3339 text.
use std::sync::Arc;

use async_trait::async_trait;
use sqlx::{Sqlite, SqlitePool, Transaction};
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

pub struct FileSqliteRepository {
    pool: SqlitePool,
    /// Pinged after each commit so the outbox dispatcher runs immediately
    /// instead of waiting for its next poll.
    outbox_wake: Arc<Notify>,
}

/// Fixed width (always six fraction digits, always `Z`), so text order is
/// time order and `ORDER BY updated_at` is correct.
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

fn size_to_db(size: ByteSize) -> Result<i64, FileError> {
    i64::try_from(size.get()).map_err(FileError::infra)
}

fn size_from_db(size: i64) -> Result<u64, FileError> {
    u64::try_from(size).map_err(FileError::infra)
}

/// Private storage shape; never leaves this module.
type Row = (Uuid, Uuid, String, String, i64, Uuid, String, String);
macro_rules! select {
    ($rest:literal) => {
        concat!(
            "SELECT id, owner_id, name, content_type, size, blob_id, uploaded_at, updated_at \
             FROM files ",
            $rest
        )
    };
}

fn to_domain(
    (id, owner, name, content_type, size, blob, uploaded_at, updated_at): Row,
) -> Result<StoredFile, FileError> {
    Ok(StoredFile::rehydrate(
        FileId::from_uuid(id),
        UserId::from_uuid(owner),
        Content {
            name: FileName::new(&name).map_err(FileError::infra)?,
            content_type: ContentType::new(&content_type)?,
            size: ByteSize::new(size_from_db(size)?).map_err(FileError::infra)?,
            blob: BlobId::from_uuid(blob),
        },
        from_text(&uploaded_at)?,
        from_text(&updated_at)?,
    ))
}

fn to_view(
    (id, owner_id, name, content_type, size, blob_id, uploaded_at, updated_at): Row,
) -> Result<FileView, FileError> {
    Ok(FileView {
        id: FileId::from_uuid(id),
        owner_id: UserId::from_uuid(owner_id),
        name,
        content_type,
        size: size_from_db(size)?,
        blob_id: BlobId::from_uuid(blob_id),
        uploaded_at: from_text(&uploaded_at)?,
        updated_at: from_text(&updated_at)?,
    })
}

impl FileSqliteRepository {
    pub fn new(pool: SqlitePool, outbox_wake: Arc<Notify>) -> Self {
        Self { pool, outbox_wake }
    }

    async fn begin(&self) -> Result<Transaction<'_, Sqlite>, FileError> {
        // Take the single write lock up front. A deferred BEGIN reads first
        // and fails with SQLITE_BUSY when two writers race to upgrade.
        self.pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(FileError::infra)
    }

    async fn load_for_write(
        tx: &mut Transaction<'_, Sqlite>,
        id: FileId,
        actor: &Actor,
    ) -> Result<StoredFile, FileError> {
        let row: Option<Row> = sqlx::query_as(select!("WHERE id = ?"))
            .bind(id.as_uuid())
            .fetch_optional(&mut **tx)
            .await
            .map_err(FileError::infra)?;
        let file = to_domain(row.ok_or(FileError::NotFound)?)?;
        can_access(actor, &file)?;
        Ok(file)
    }

    async fn append_outbox(
        tx: &mut Transaction<'_, Sqlite>,
        events: &[FileEvent],
    ) -> Result<(), FileError> {
        for e in to_envelopes(events) {
            sqlx::query(
                "INSERT INTO outbox (id, name, payload, correlation_id, traceparent)
                 VALUES (?, ?, ?, ?, ?)",
            )
            .bind(e.id)
            .bind(e.name)
            .bind(e.payload.to_string())
            .bind(e.correlation_id)
            .bind(e.traceparent)
            .execute(&mut **tx)
            .await
            .map_err(FileError::infra)?;
        }
        Ok(())
    }

    async fn commit(&self, tx: Transaction<'_, Sqlite>) -> Result<(), FileError> {
        tx.commit().await.map_err(FileError::infra)?;
        self.outbox_wake.notify_waiters();
        Ok(())
    }
}

#[async_trait]
impl FileRepository for FileSqliteRepository {
    async fn add(&self, file: &StoredFile, events: &[FileEvent]) -> Result<(), FileError> {
        let c = file.content();
        let mut tx = self.begin().await?;
        sqlx::query(
            "INSERT INTO files
               (id, owner_id, name, content_type, size, blob_id, uploaded_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(file.id().as_uuid())
        .bind(file.owner().as_uuid())
        .bind(c.name.as_str())
        .bind(c.content_type.as_str())
        .bind(size_to_db(c.size)?)
        .bind(c.blob.as_uuid())
        .bind(to_text(file.uploaded_at())?)
        .bind(to_text(file.updated_at())?)
        .execute(&mut *tx)
        .await
        .map_err(|e| match e.as_database_error() {
            Some(db) if db.is_unique_violation() => FileError::AlreadyExists,
            _ => FileError::infra(e),
        })?;
        Self::append_outbox(&mut tx, events).await?;
        self.commit(tx).await
    }

    async fn get(&self, id: FileId, actor: &Actor) -> Result<StoredFile, FileError> {
        let row: Option<Row> = sqlx::query_as(select!("WHERE id = ?"))
            .bind(id.as_uuid())
            .fetch_optional(&self.pool)
            .await
            .map_err(FileError::infra)?;
        let file = to_domain(row.ok_or(FileError::NotFound)?)?;
        can_access(actor, &file)?;
        Ok(file)
    }

    async fn update(
        &self,
        id: FileId,
        actor: &Actor,
        f: UpdateFn<'_>,
    ) -> Result<StoredFile, FileError> {
        let mut tx = self.begin().await?;
        let mut file = Self::load_for_write(&mut tx, id, actor).await?;
        // Any `?` from here drops `tx`, which rolls back.
        let events = f(&mut file)?;
        let c = file.content();
        sqlx::query(
            "UPDATE files SET name = ?, content_type = ?, size = ?, blob_id = ?, updated_at = ?
             WHERE id = ?",
        )
        .bind(c.name.as_str())
        .bind(c.content_type.as_str())
        .bind(size_to_db(c.size)?)
        .bind(c.blob.as_uuid())
        .bind(to_text(file.updated_at())?)
        .bind(id.as_uuid())
        .execute(&mut *tx)
        .await
        .map_err(FileError::infra)?;
        Self::append_outbox(&mut tx, &events).await?;
        self.commit(tx).await?;
        Ok(file)
    }

    async fn delete(&self, id: FileId, actor: &Actor, f: DeleteFn<'_>) -> Result<(), FileError> {
        let mut tx = self.begin().await?;
        let file = Self::load_for_write(&mut tx, id, actor).await?;
        let events = f(&file)?;
        sqlx::query("DELETE FROM files WHERE id = ?")
            .bind(id.as_uuid())
            .execute(&mut *tx)
            .await
            .map_err(FileError::infra)?;
        Self::append_outbox(&mut tx, &events).await?;
        self.commit(tx).await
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
impl FileReadModel for FileSqliteRepository {
    async fn visible_to(
        &self,
        actor: &Actor,
        page: PageRequest,
    ) -> Result<Page<FileView>, FileError> {
        let after = page.after();
        let rows: Vec<Row> = if actor.role == Role::Admin {
            sqlx::query_as(select!(
                "WHERE (updated_at, id) < (?, ?)
                 ORDER BY updated_at DESC, id DESC LIMIT ?"
            ))
            .bind(to_text(after.at)?)
            .bind(after.id)
            .bind(page.fetch())
            .fetch_all(&self.pool)
            .await
        } else {
            sqlx::query_as(select!(
                "WHERE owner_id = ? AND (updated_at, id) < (?, ?)
                 ORDER BY updated_at DESC, id DESC LIMIT ?"
            ))
            .bind(actor.id.as_uuid())
            .bind(to_text(after.at)?)
            .bind(after.id)
            .bind(page.fetch())
            .fetch_all(&self.pool)
            .await
        }
        .map_err(FileError::infra)?;
        let files = rows.into_iter().map(to_view).collect::<Result<_, _>>()?;
        Ok(Page::from_fetched(page, files, position))
    }

    async fn by_id(&self, id: FileId, actor: &Actor) -> Result<FileView, FileError> {
        let row: Option<Row> = sqlx::query_as(select!("WHERE id = ?"))
            .bind(id.as_uuid())
            .fetch_optional(&self.pool)
            .await
            .map_err(FileError::infra)?;
        match row {
            Some(row) if may_access(actor, UserId::from_uuid(row.1)) => to_view(row),
            _ => Err(FileError::NotFound),
        }
    }
}
