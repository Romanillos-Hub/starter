//! libSQL repository and read model (Bunny Database, libsql-server). The SQL
//! and the stored shapes are SQLite's (same migrations); the client is the
//! `libsql` crate over HTTP. A write is one interactive transaction: it
//! starts with `BEGIN IMMEDIATE` (SQLite's `SELECT ... FOR UPDATE`), and the
//! outbox insert rides in it with the note change, all or nothing.
use std::sync::Arc;

use async_trait::async_trait;
use libsql::{Connection, Transaction, TransactionBehavior, params};
use time::{
    OffsetDateTime, PrimitiveDateTime, format_description::BorrowedFormatItem,
    macros::format_description,
};
use tokio::sync::Notify;
use uuid::Uuid;

use app::{io::NoteView, query::NoteReadModel};
use common::{
    messaging::to_envelopes,
    paginate::{Cursor, Page, PageRequest},
};
use domain::{
    Actor, Role, UserId,
    note::{
        Body, DeleteFn, Note, NoteError, NoteEvent, NoteId, NoteRepository, Title, UpdateFn,
        can_access, may_access,
    },
};

pub struct NoteLibsqlRepository {
    db: std::sync::Arc<libsql::Database>,
    /// Pinged after each commit so the outbox dispatcher runs immediately
    /// instead of waiting for its next poll.
    outbox_wake: Arc<Notify>,
}

/// Fixed width (always six fraction digits, always `Z`), so text order is
/// time order and `ORDER BY updated_at` is correct. Same format as SQLite.
const TIMESTAMP: &[BorrowedFormatItem<'static>] =
    format_description!("[year]-[month]-[day]T[hour]:[minute]:[second].[subsecond digits:6]Z");

fn to_text(t: OffsetDateTime) -> Result<String, NoteError> {
    t.to_offset(time::UtcOffset::UTC)
        .format(TIMESTAMP)
        .map_err(NoteError::infra)
}

fn from_text(s: &str) -> Result<OffsetDateTime, NoteError> {
    Ok(PrimitiveDateTime::parse(s, TIMESTAMP)
        .map_err(NoteError::infra)?
        .assume_utc())
}

fn blob(id: Uuid) -> Vec<u8> {
    id.as_bytes().to_vec()
}

const SELECT: &str = "SELECT id, owner_id, title, body, created_at, updated_at FROM notes";

/// Private storage shape; never leaves this module.
struct Row {
    id: Uuid,
    owner: Uuid,
    title: String,
    body: String,
    created_at: String,
    updated_at: String,
}

impl Row {
    fn read(row: &libsql::Row) -> Result<Self, NoteError> {
        let uuid = |idx| -> Result<Uuid, NoteError> {
            let bytes: Vec<u8> = row.get(idx).map_err(NoteError::infra)?;
            Uuid::from_slice(&bytes).map_err(NoteError::infra)
        };
        let text = |idx| -> Result<String, NoteError> { row.get(idx).map_err(NoteError::infra) };
        Ok(Self {
            id: uuid(0)?,
            owner: uuid(1)?,
            title: text(2)?,
            body: text(3)?,
            created_at: text(4)?,
            updated_at: text(5)?,
        })
    }

    fn into_domain(self) -> Result<Note, NoteError> {
        Ok(Note::rehydrate(
            NoteId::from_uuid(self.id),
            UserId::from_uuid(self.owner),
            Title::new(&self.title).map_err(NoteError::infra)?,
            Body::new(&self.body).map_err(NoteError::infra)?,
            from_text(&self.created_at)?,
            from_text(&self.updated_at)?,
        ))
    }

    fn into_view(self) -> Result<NoteView, NoteError> {
        Ok(NoteView {
            id: NoteId::from_uuid(self.id),
            owner_id: UserId::from_uuid(self.owner),
            title: self.title,
            body: self.body,
            created_at: from_text(&self.created_at)?,
            updated_at: from_text(&self.updated_at)?,
        })
    }
}

async fn fetch_one(conn: &Connection, id: NoteId) -> Result<Option<Row>, NoteError> {
    let mut rows = conn
        .query(&format!("{SELECT} WHERE id = ?1"), [blob(id.as_uuid())])
        .await
        .map_err(NoteError::infra)?;
    match rows.next().await.map_err(NoteError::infra)? {
        Some(row) => Row::read(&row).map(Some),
        None => Ok(None),
    }
}

async fn fetch_all(
    conn: &Connection,
    sql: &str,
    params: impl libsql::params::IntoParams,
) -> Result<Vec<Row>, NoteError> {
    let mut rows = conn.query(sql, params).await.map_err(NoteError::infra)?;
    let mut out = Vec::new();
    while let Some(row) = rows.next().await.map_err(NoteError::infra)? {
        out.push(Row::read(&row)?);
    }
    Ok(out)
}

impl NoteLibsqlRepository {
    pub fn new(db: std::sync::Arc<libsql::Database>, outbox_wake: Arc<Notify>) -> Self {
        Self { db, outbox_wake }
    }

    /// A connection for one operation: free, it shares the `Database`'s HTTP
    /// client (the `libsql-remote-pooled` fork).
    fn conn(&self) -> Result<Connection, NoteError> {
        self.db.connect().map_err(NoteError::infra)
    }

    async fn begin(&self) -> Result<Transaction, NoteError> {
        // Take the single write lock up front. A deferred BEGIN reads first
        // and fails with SQLITE_BUSY when two writers race to upgrade.
        self.conn()?
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .await
            .map_err(NoteError::infra)
    }

    /// Commit on `Ok`, roll back on `Err`. Explicit, because dropping a
    /// remote transaction only rolls back on a best-effort background task.
    async fn finish<T>(
        &self,
        tx: Transaction,
        result: Result<T, NoteError>,
    ) -> Result<T, NoteError> {
        match result {
            Ok(done) => {
                tx.commit().await.map_err(NoteError::infra)?;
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
        id: NoteId,
        actor: &Actor,
    ) -> Result<Note, NoteError> {
        let note = fetch_one(tx, id)
            .await?
            .ok_or(NoteError::NotFound)?
            .into_domain()?;
        can_access(actor, &note)?;
        Ok(note)
    }

    async fn append_outbox(tx: &Transaction, events: &[NoteEvent]) -> Result<(), NoteError> {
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
            .map_err(NoteError::infra)?;
        }
        Ok(())
    }

    async fn insert(tx: &Transaction, note: &Note, events: &[NoteEvent]) -> Result<(), NoteError> {
        tx.execute(
            "INSERT INTO notes (id, owner_id, title, body, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                blob(note.id().as_uuid()),
                blob(note.owner().as_uuid()),
                note.title().as_str(),
                note.body().as_str(),
                to_text(note.created_at())?,
                to_text(note.updated_at())?
            ],
        )
        .await
        .map_err(|e| {
            // Hrana reports SQLite's message; there is no typed code.
            if e.to_string().contains("UNIQUE constraint failed") {
                NoteError::AlreadyExists
            } else {
                NoteError::infra(e)
            }
        })?;
        Self::append_outbox(tx, events).await
    }

    async fn change(
        tx: &Transaction,
        id: NoteId,
        actor: &Actor,
        f: UpdateFn<'_>,
    ) -> Result<Note, NoteError> {
        let mut note = Self::load_for_write(tx, id, actor).await?;
        let events = f(&mut note)?;
        tx.execute(
            "UPDATE notes SET title = ?1, body = ?2, updated_at = ?3 WHERE id = ?4",
            params![
                note.title().as_str(),
                note.body().as_str(),
                to_text(note.updated_at())?,
                blob(id.as_uuid())
            ],
        )
        .await
        .map_err(NoteError::infra)?;
        Self::append_outbox(tx, &events).await?;
        Ok(note)
    }

    async fn remove(
        tx: &Transaction,
        id: NoteId,
        actor: &Actor,
        f: DeleteFn<'_>,
    ) -> Result<(), NoteError> {
        let note = Self::load_for_write(tx, id, actor).await?;
        let events = f(&note)?;
        tx.execute("DELETE FROM notes WHERE id = ?1", [blob(id.as_uuid())])
            .await
            .map_err(NoteError::infra)?;
        Self::append_outbox(tx, &events).await
    }
}

#[async_trait]
impl NoteRepository for NoteLibsqlRepository {
    async fn add(&self, note: &Note, events: &[NoteEvent]) -> Result<(), NoteError> {
        let tx = self.begin().await?;
        let result = Self::insert(&tx, note, events).await;
        self.finish(tx, result).await
    }

    async fn get(&self, id: NoteId, actor: &Actor) -> Result<Note, NoteError> {
        let note = fetch_one(&self.conn()?, id)
            .await?
            .ok_or(NoteError::NotFound)?
            .into_domain()?;
        can_access(actor, &note)?;
        Ok(note)
    }

    async fn update(&self, id: NoteId, actor: &Actor, f: UpdateFn<'_>) -> Result<Note, NoteError> {
        let tx = self.begin().await?;
        let result = Self::change(&tx, id, actor, f).await;
        self.finish(tx, result).await
    }

    async fn delete(&self, id: NoteId, actor: &Actor, f: DeleteFn<'_>) -> Result<(), NoteError> {
        let tx = self.begin().await?;
        let result = Self::remove(&tx, id, actor, f).await;
        self.finish(tx, result).await
    }
}

/// Where a note is in the list: what `visible_to` orders by.
fn position(note: &NoteView) -> Cursor {
    Cursor {
        at: note.updated_at,
        id: note.id.as_uuid(),
    }
}

#[async_trait]
impl NoteReadModel for NoteLibsqlRepository {
    async fn visible_to(
        &self,
        actor: &Actor,
        page: PageRequest,
    ) -> Result<Page<NoteView>, NoteError> {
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
        let notes = rows
            .into_iter()
            .map(Row::into_view)
            .collect::<Result<_, _>>()?;
        Ok(Page::from_fetched(page, notes, position))
    }

    async fn by_id(&self, id: NoteId, actor: &Actor) -> Result<NoteView, NoteError> {
        match fetch_one(&self.conn()?, id).await? {
            Some(row) if may_access(actor, UserId::from_uuid(row.owner)) => row.into_view(),
            _ => Err(NoteError::NotFound),
        }
    }
}
