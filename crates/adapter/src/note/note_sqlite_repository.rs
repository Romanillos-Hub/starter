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

pub struct NoteSqliteRepository {
    pool: SqlitePool,
    /// Pinged after each commit so the outbox dispatcher runs immediately
    /// instead of waiting for its next poll.
    outbox_wake: Arc<Notify>,
}

/// Fixed width (always six fraction digits, always `Z`), so text order is
/// time order and `ORDER BY updated_at` is correct.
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

/// Private storage shape; never leaves this module.
type Row = (Uuid, Uuid, String, String, String, String);
macro_rules! select {
    ($rest:literal) => {
        concat!(
            "SELECT id, owner_id, title, body, created_at, updated_at FROM notes ",
            $rest
        )
    };
}

fn to_domain((id, owner, title, body, created_at, updated_at): Row) -> Result<Note, NoteError> {
    Ok(Note::rehydrate(
        NoteId::from_uuid(id),
        UserId::from_uuid(owner),
        Title::new(&title).map_err(NoteError::infra)?,
        Body::new(&body).map_err(NoteError::infra)?,
        from_text(&created_at)?,
        from_text(&updated_at)?,
    ))
}

fn to_view(
    (id, owner_id, title, body, created_at, updated_at): Row,
) -> Result<NoteView, NoteError> {
    Ok(NoteView {
        id: NoteId::from_uuid(id),
        owner_id: UserId::from_uuid(owner_id),
        title,
        body,
        created_at: from_text(&created_at)?,
        updated_at: from_text(&updated_at)?,
    })
}

impl NoteSqliteRepository {
    pub fn new(pool: SqlitePool, outbox_wake: Arc<Notify>) -> Self {
        Self { pool, outbox_wake }
    }

    async fn begin(&self) -> Result<Transaction<'_, Sqlite>, NoteError> {
        // Take the single write lock up front. A deferred BEGIN reads first
        // and fails with SQLITE_BUSY when two writers race to upgrade.
        self.pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(NoteError::infra)
    }

    async fn load_for_write(
        tx: &mut Transaction<'_, Sqlite>,
        id: NoteId,
        actor: &Actor,
    ) -> Result<Note, NoteError> {
        let row: Option<Row> = sqlx::query_as(select!("WHERE id = ?"))
            .bind(id.as_uuid())
            .fetch_optional(&mut **tx)
            .await
            .map_err(NoteError::infra)?;
        let note = to_domain(row.ok_or(NoteError::NotFound)?)?;
        can_access(actor, &note)?;
        Ok(note)
    }

    async fn append_outbox(
        tx: &mut Transaction<'_, Sqlite>,
        events: &[NoteEvent],
    ) -> Result<(), NoteError> {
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
            .map_err(NoteError::infra)?;
        }
        Ok(())
    }

    async fn commit(&self, tx: Transaction<'_, Sqlite>) -> Result<(), NoteError> {
        tx.commit().await.map_err(NoteError::infra)?;
        self.outbox_wake.notify_waiters();
        Ok(())
    }
}

#[async_trait]
impl NoteRepository for NoteSqliteRepository {
    async fn add(&self, note: &Note, events: &[NoteEvent]) -> Result<(), NoteError> {
        let mut tx = self.begin().await?;
        sqlx::query(
            "INSERT INTO notes (id, owner_id, title, body, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(note.id().as_uuid())
        .bind(note.owner().as_uuid())
        .bind(note.title().as_str())
        .bind(note.body().as_str())
        .bind(to_text(note.created_at())?)
        .bind(to_text(note.updated_at())?)
        .execute(&mut *tx)
        .await
        .map_err(|e| match e.as_database_error() {
            Some(db) if db.is_unique_violation() => NoteError::AlreadyExists,
            _ => NoteError::infra(e),
        })?;
        Self::append_outbox(&mut tx, events).await?;
        self.commit(tx).await
    }

    async fn get(&self, id: NoteId, actor: &Actor) -> Result<Note, NoteError> {
        let row: Option<Row> = sqlx::query_as(select!("WHERE id = ?"))
            .bind(id.as_uuid())
            .fetch_optional(&self.pool)
            .await
            .map_err(NoteError::infra)?;
        let note = to_domain(row.ok_or(NoteError::NotFound)?)?;
        can_access(actor, &note)?;
        Ok(note)
    }

    async fn update(&self, id: NoteId, actor: &Actor, f: UpdateFn<'_>) -> Result<Note, NoteError> {
        let mut tx = self.begin().await?;
        let mut note = Self::load_for_write(&mut tx, id, actor).await?;
        // Any `?` from here drops `tx`, which rolls back.
        let events = f(&mut note)?;
        sqlx::query("UPDATE notes SET title = ?, body = ?, updated_at = ? WHERE id = ?")
            .bind(note.title().as_str())
            .bind(note.body().as_str())
            .bind(to_text(note.updated_at())?)
            .bind(id.as_uuid())
            .execute(&mut *tx)
            .await
            .map_err(NoteError::infra)?;
        Self::append_outbox(&mut tx, &events).await?;
        self.commit(tx).await?;
        Ok(note)
    }

    async fn delete(&self, id: NoteId, actor: &Actor, f: DeleteFn<'_>) -> Result<(), NoteError> {
        let mut tx = self.begin().await?;
        let note = Self::load_for_write(&mut tx, id, actor).await?;
        let events = f(&note)?;
        sqlx::query("DELETE FROM notes WHERE id = ?")
            .bind(id.as_uuid())
            .execute(&mut *tx)
            .await
            .map_err(NoteError::infra)?;
        Self::append_outbox(&mut tx, &events).await?;
        self.commit(tx).await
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
impl NoteReadModel for NoteSqliteRepository {
    async fn visible_to(
        &self,
        actor: &Actor,
        page: PageRequest,
    ) -> Result<Page<NoteView>, NoteError> {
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
        .map_err(NoteError::infra)?;
        let notes = rows.into_iter().map(to_view).collect::<Result<_, _>>()?;
        Ok(Page::from_fetched(page, notes, position))
    }

    async fn by_id(&self, id: NoteId, actor: &Actor) -> Result<NoteView, NoteError> {
        let row: Option<Row> = sqlx::query_as(select!("WHERE id = ?"))
            .bind(id.as_uuid())
            .fetch_optional(&self.pool)
            .await
            .map_err(NoteError::infra)?;
        match row {
            Some(row) if may_access(actor, UserId::from_uuid(row.1)) => to_view(row),
            _ => Err(NoteError::NotFound),
        }
    }
}
