//! libSQL repository and read model (Bunny Database, libsql-server). The SQL
//! and the stored shapes are `SQLite`'s (same migrations); a write is one
//! interactive transaction that starts with `BEGIN IMMEDIATE`. See
//! `note_libsql_repository.rs`.
use std::sync::Arc;

use async_trait::async_trait;
use libsql::{Connection, Transaction, TransactionBehavior, Value, params};
use time::{
    OffsetDateTime, PrimitiveDateTime, format_description::BorrowedFormatItem,
    macros::format_description,
};
use tokio::sync::Notify;
use uuid::Uuid;

use app::{
    io::{MembershipView, OrganizationView},
    query::OrganizationReadModel,
};
use common::{
    messaging::to_envelopes,
    paginate::{Cursor, Page, PageRequest},
};
use domain::{
    Actor, Role, UserId,
    organization::{
        Member, MemberRole, Membership, MembershipId, MembershipRemoveFn, MembershipUpdateFn,
        Organization, OrganizationError, OrganizationEvent, OrganizationId, OrganizationName,
        OrganizationRepository, OrganizationUpdateFn,
    },
};

pub struct OrganizationLibsqlRepository {
    db: Arc<libsql::Database>,
    /// Pinged after each commit so the outbox dispatcher runs immediately
    /// instead of waiting for its next poll.
    outbox_wake: Arc<Notify>,
}

/// Fixed width (always six fraction digits, always `Z`), so text order is
/// time order. Same format as `SQLite`.
const TIMESTAMP: &[BorrowedFormatItem<'static>] =
    format_description!("[year]-[month]-[day]T[hour]:[minute]:[second].[subsecond digits:6]Z");

fn to_text(t: OffsetDateTime) -> Result<String, OrganizationError> {
    t.to_offset(time::UtcOffset::UTC)
        .format(TIMESTAMP)
        .map_err(OrganizationError::infra)
}

fn blob(id: Uuid) -> Vec<u8> {
    id.as_bytes().to_vec()
}

/// Typed reads of one row, by column position.
struct Columns(libsql::Row);

impl Columns {
    fn uuid(&self, column: i32) -> Result<Uuid, OrganizationError> {
        let bytes: Vec<u8> = self.0.get(column).map_err(OrganizationError::infra)?;
        Uuid::from_slice(&bytes).map_err(OrganizationError::infra)
    }
    fn text(&self, column: i32) -> Result<String, OrganizationError> {
        self.0.get(column).map_err(OrganizationError::infra)
    }
    fn time(&self, column: i32) -> Result<OffsetDateTime, OrganizationError> {
        Ok(PrimitiveDateTime::parse(&self.text(column)?, TIMESTAMP)
            .map_err(OrganizationError::infra)?
            .assume_utc())
    }
}

async fn fetch_all(
    conn: &Connection,
    sql: &str,
    params: impl libsql::params::IntoParams,
) -> Result<Vec<Columns>, OrganizationError> {
    let mut rows = conn
        .query(sql, params)
        .await
        .map_err(OrganizationError::infra)?;
    let mut out = Vec::new();
    while let Some(row) = rows.next().await.map_err(OrganizationError::infra)? {
        out.push(Columns(row));
    }
    Ok(out)
}

async fn fetch_one(
    conn: &Connection,
    sql: &str,
    params: impl libsql::params::IntoParams,
) -> Result<Option<Columns>, OrganizationError> {
    Ok(fetch_all(conn, sql, params).await?.into_iter().next())
}

/// `?1, ?2, ...`: as many as ids.
fn placeholders(count: usize) -> String {
    let all: Vec<_> = (1..=count).map(|n| format!("?{n}")).collect();
    all.join(", ")
}

impl OrganizationLibsqlRepository {
    pub fn new(db: Arc<libsql::Database>, outbox_wake: Arc<Notify>) -> Self {
        Self { db, outbox_wake }
    }

    fn conn(&self) -> Result<Connection, OrganizationError> {
        self.db.connect().map_err(OrganizationError::infra)
    }

    async fn begin(&self) -> Result<Transaction, OrganizationError> {
        self.conn()?
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .await
            .map_err(OrganizationError::infra)
    }

    /// Commit on `Ok`, roll back on `Err`. Explicit, because dropping a
    /// remote transaction only rolls back on a best-effort background task.
    async fn finish<T>(
        &self,
        tx: Transaction,
        result: Result<T, OrganizationError>,
    ) -> Result<T, OrganizationError> {
        match result {
            Ok(done) => {
                tx.commit().await.map_err(OrganizationError::infra)?;
                self.outbox_wake.notify_waiters();
                Ok(done)
            }
            Err(e) => {
                let _ = tx.rollback().await;
                Err(e)
            }
        }
    }

    async fn append_outbox(
        tx: &Transaction,
        events: &[OrganizationEvent],
    ) -> Result<(), OrganizationError> {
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
            .map_err(OrganizationError::infra)?;
        }
        Ok(())
    }

    /// `BEGIN IMMEDIATE` already holds the lock.
    async fn load(
        conn: &Connection,
        id: OrganizationId,
    ) -> Result<Organization, OrganizationError> {
        fetch_one(
            conn,
            "SELECT id, name, created_at, updated_at FROM organizations WHERE id = ?1",
            [blob(id.as_uuid())],
        )
        .await?
        .ok_or(OrganizationError::NotFound)
        .and_then(|row| to_organization(&row))
    }

    async fn load_membership(
        conn: &Connection,
        member: &Member,
        id: MembershipId,
    ) -> Result<Membership, OrganizationError> {
        fetch_one(
            conn,
            &format!("{MEMBERSHIPS} WHERE id = ?1 AND organization_id = ?2"),
            params![blob(id.as_uuid()), blob(member.organization.as_uuid())],
        )
        .await?
        .ok_or(OrganizationError::MembershipNotFound)
        .and_then(|row| to_membership(&row))
    }

    async fn others_manage(
        tx: &Transaction,
        member: &Member,
        id: MembershipId,
    ) -> Result<bool, OrganizationError> {
        let other = fetch_one(
            tx,
            "SELECT id FROM memberships
             WHERE organization_id = ?1 AND role = 'manager' AND id <> ?2 LIMIT 1",
            params![blob(member.organization.as_uuid()), blob(id.as_uuid())],
        )
        .await?;
        Ok(other.is_some())
    }

    async fn insert_membership(
        tx: &Transaction,
        membership: &Membership,
    ) -> Result<(), OrganizationError> {
        tx.execute(
            "INSERT INTO memberships
                 (id, organization_id, user_id, email, role, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                blob(membership.id().as_uuid()),
                blob(membership.organization().as_uuid()),
                blob(membership.user().as_uuid()),
                membership.email(),
                membership.role().as_str(),
                to_text(membership.created_at())?,
                to_text(membership.updated_at())?
            ],
        )
        .await
        .map_err(|e| {
            // Hrana reports SQLite's message; there is no typed code.
            let message = e.to_string();
            if !message.contains("UNIQUE constraint failed") {
                OrganizationError::infra(e)
            } else if message.contains("memberships.user_id") {
                OrganizationError::AlreadyMember
            } else {
                OrganizationError::MembershipAlreadyExists
            }
        })?;
        Ok(())
    }

    async fn insert(
        tx: &Transaction,
        organization: &Organization,
        manager: &Membership,
        events: &[OrganizationEvent],
    ) -> Result<(), OrganizationError> {
        tx.execute(
            "INSERT INTO organizations (id, name, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4)",
            params![
                blob(organization.id().as_uuid()),
                organization.name().as_str(),
                to_text(organization.created_at())?,
                to_text(organization.updated_at())?
            ],
        )
        .await
        .map_err(|e| {
            if e.to_string().contains("UNIQUE constraint failed") {
                OrganizationError::AlreadyExists
            } else {
                OrganizationError::infra(e)
            }
        })?;
        Self::insert_membership(tx, manager).await?;
        Self::append_outbox(tx, events).await
    }

    async fn change(
        tx: &Transaction,
        member: &Member,
        f: OrganizationUpdateFn<'_>,
    ) -> Result<Organization, OrganizationError> {
        let mut organization = Self::load(tx, member.organization).await?;
        let events = f(&mut organization)?;
        tx.execute(
            "UPDATE organizations SET name = ?1, updated_at = ?2 WHERE id = ?3",
            params![
                organization.name().as_str(),
                to_text(organization.updated_at())?,
                blob(organization.id().as_uuid())
            ],
        )
        .await
        .map_err(OrganizationError::infra)?;
        Self::append_outbox(tx, &events).await?;
        Ok(organization)
    }

    async fn change_membership(
        tx: &Transaction,
        member: &Member,
        id: MembershipId,
        f: MembershipUpdateFn<'_>,
    ) -> Result<Membership, OrganizationError> {
        let mut membership = Self::load_membership(tx, member, id).await?;
        let events = f(&mut membership, Self::others_manage(tx, member, id).await?)?;
        tx.execute(
            "UPDATE memberships SET role = ?1, updated_at = ?2 WHERE id = ?3",
            params![
                membership.role().as_str(),
                to_text(membership.updated_at())?,
                blob(id.as_uuid())
            ],
        )
        .await
        .map_err(OrganizationError::infra)?;
        Self::append_outbox(tx, &events).await?;
        Ok(membership)
    }

    async fn delete_membership(
        tx: &Transaction,
        member: &Member,
        id: MembershipId,
        f: MembershipRemoveFn<'_>,
    ) -> Result<(), OrganizationError> {
        let membership = Self::load_membership(tx, member, id).await?;
        let events = f(&membership, Self::others_manage(tx, member, id).await?)?;
        tx.execute(
            "DELETE FROM memberships WHERE id = ?1",
            [blob(id.as_uuid())],
        )
        .await
        .map_err(OrganizationError::infra)?;
        Self::append_outbox(tx, &events).await
    }
}

const MEMBERSHIPS: &str =
    "SELECT id, organization_id, user_id, email, role, created_at, updated_at FROM memberships";

/// From `id, name, created_at, updated_at`.
fn to_organization(row: &Columns) -> Result<Organization, OrganizationError> {
    Ok(Organization::rehydrate(
        OrganizationId::from_uuid(row.uuid(0)?),
        OrganizationName::new(&row.text(1)?).map_err(OrganizationError::infra)?,
        row.time(2)?,
        row.time(3)?,
    ))
}

/// From the columns of `MEMBERSHIPS`.
fn to_membership(row: &Columns) -> Result<Membership, OrganizationError> {
    Ok(Membership::rehydrate(
        MembershipId::from_uuid(row.uuid(0)?),
        OrganizationId::from_uuid(row.uuid(1)?),
        UserId::from_uuid(row.uuid(2)?),
        row.text(3)?,
        MemberRole::from_name(&row.text(4)?),
        row.time(5)?,
        row.time(6)?,
    ))
}

fn to_view(row: &Columns) -> Result<MembershipView, OrganizationError> {
    to_membership(row).map(|membership| MembershipView::from(&membership))
}

#[async_trait]
impl OrganizationRepository for OrganizationLibsqlRepository {
    async fn add(
        &self,
        organization: &Organization,
        manager: &Membership,
        events: &[OrganizationEvent],
    ) -> Result<(), OrganizationError> {
        let tx = self.begin().await?;
        let result = Self::insert(&tx, organization, manager, events).await;
        self.finish(tx, result).await
    }

    async fn member(&self, id: OrganizationId, actor: &Actor) -> Result<Member, OrganizationError> {
        let conn = self.conn()?;
        let organization = blob(id.as_uuid());
        let found = fetch_one(
            &conn,
            "SELECT id, role FROM memberships WHERE organization_id = ?1 AND user_id = ?2",
            params![organization.clone(), blob(actor.id.as_uuid())],
        )
        .await?;
        let stored = match found {
            Some(row) => Some((
                MembershipId::from_uuid(row.uuid(0)?),
                MemberRole::from_name(&row.text(1)?),
            )),
            // Whoever is not in it only gets in as an administrator, and
            // only if it exists.
            None if actor.role == Role::Admin => {
                Self::load(&conn, id).await?;
                None
            }
            None => None,
        };
        Member::resolve(id, actor, stored)
    }

    async fn update(
        &self,
        member: &Member,
        f: OrganizationUpdateFn<'_>,
    ) -> Result<Organization, OrganizationError> {
        let tx = self.begin().await?;
        let result = Self::change(&tx, member, f).await;
        self.finish(tx, result).await
    }

    async fn add_membership(
        &self,
        membership: &Membership,
        events: &[OrganizationEvent],
    ) -> Result<(), OrganizationError> {
        let tx = self.begin().await?;
        let result = match Self::insert_membership(&tx, membership).await {
            Ok(()) => Self::append_outbox(&tx, events).await,
            Err(e) => Err(e),
        };
        self.finish(tx, result).await
    }

    async fn organization_of(&self, id: MembershipId) -> Result<OrganizationId, OrganizationError> {
        fetch_one(
            &self.conn()?,
            "SELECT organization_id FROM memberships WHERE id = ?1",
            [blob(id.as_uuid())],
        )
        .await?
        .ok_or(OrganizationError::MembershipNotFound)
        .and_then(|row| row.uuid(0).map(OrganizationId::from_uuid))
    }

    async fn update_membership(
        &self,
        member: &Member,
        id: MembershipId,
        f: MembershipUpdateFn<'_>,
    ) -> Result<Membership, OrganizationError> {
        let tx = self.begin().await?;
        let result = Self::change_membership(&tx, member, id, f).await;
        self.finish(tx, result).await
    }

    async fn remove_membership(
        &self,
        member: &Member,
        id: MembershipId,
        f: MembershipRemoveFn<'_>,
    ) -> Result<(), OrganizationError> {
        let tx = self.begin().await?;
        let result = Self::delete_membership(&tx, member, id, f).await;
        self.finish(tx, result).await
    }
}

#[async_trait]
impl OrganizationReadModel for OrganizationLibsqlRepository {
    async fn organizations_of(
        &self,
        actor: &Actor,
        page: PageRequest,
    ) -> Result<Page<OrganizationView>, OrganizationError> {
        let conn = self.conn()?;
        let after = page.after();
        let (at, id, limit) = (to_text(after.at)?, blob(after.id), page.fetch());
        let rows = if actor.role == Role::Admin {
            fetch_all(
                &conn,
                "SELECT id, name, created_at, updated_at, 'manager' FROM organizations
                 WHERE (created_at, id) < (?1, ?2)
                 ORDER BY created_at DESC, id DESC LIMIT ?3",
                params![at, id, limit],
            )
            .await?
        } else {
            fetch_all(
                &conn,
                "SELECT o.id, o.name, o.created_at, o.updated_at, m.role
                 FROM memberships m JOIN organizations o ON o.id = m.organization_id
                 WHERE m.user_id = ?1 AND (o.created_at, o.id) < (?2, ?3)
                 ORDER BY o.created_at DESC, o.id DESC LIMIT ?4",
                params![blob(actor.id.as_uuid()), at, id, limit],
            )
            .await?
        };
        let organizations = rows
            .iter()
            .map(|row| {
                let role = MemberRole::from_name(&row.text(4)?);
                Ok(OrganizationView::new(&to_organization(row)?, role))
            })
            .collect::<Result<_, OrganizationError>>()?;
        Ok(Page::from_fetched(
            page,
            organizations,
            |o: &OrganizationView| Cursor {
                at: o.created_at,
                id: o.id.as_uuid(),
            },
        ))
    }

    async fn organization(&self, member: &Member) -> Result<OrganizationView, OrganizationError> {
        let organization = Self::load(&self.conn()?, member.organization).await?;
        Ok(OrganizationView::new(&organization, member.role))
    }

    async fn memberships(
        &self,
        member: &Member,
        page: PageRequest,
    ) -> Result<Page<MembershipView>, OrganizationError> {
        let after = page.after();
        let rows = fetch_all(
            &self.conn()?,
            &format!(
                "{MEMBERSHIPS} WHERE organization_id = ?1 AND (created_at, id) < (?2, ?3)
                 ORDER BY created_at DESC, id DESC LIMIT ?4"
            ),
            params![
                blob(member.organization.as_uuid()),
                to_text(after.at)?,
                blob(after.id),
                page.fetch()
            ],
        )
        .await?;
        let memberships = rows.iter().map(to_view).collect::<Result<_, _>>()?;
        Ok(Page::from_fetched(
            page,
            memberships,
            |m: &MembershipView| Cursor {
                at: m.created_at,
                id: m.id.as_uuid(),
            },
        ))
    }

    async fn membership(
        &self,
        member: &Member,
        id: MembershipId,
    ) -> Result<MembershipView, OrganizationError> {
        let membership = Self::load_membership(&self.conn()?, member, id).await?;
        Ok(MembershipView::from(&membership))
    }

    async fn memberships_by_id(
        &self,
        ids: &[MembershipId],
    ) -> Result<Vec<MembershipView>, OrganizationError> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let sql = format!("{MEMBERSHIPS} WHERE id IN ({})", placeholders(ids.len()));
        let ids: Vec<Value> = ids.iter().map(|id| blob(id.as_uuid()).into()).collect();
        let rows = fetch_all(&self.conn()?, &sql, ids).await?;
        rows.iter().map(to_view).collect()
    }
}
