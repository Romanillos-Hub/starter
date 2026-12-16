//! Postgres repository and read model: the same contract as SQLite's,
//! written separately so it can use Postgres types and row locks.
use std::sync::Arc;

use async_trait::async_trait;
use sqlx::{PgPool, Postgres, QueryBuilder, Transaction};
use time::OffsetDateTime;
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

pub struct OrganizationPostgresRepository {
    pool: PgPool,
    /// Pinged after each commit so the outbox dispatcher runs immediately
    /// instead of waiting for its next poll.
    outbox_wake: Arc<Notify>,
}

/// Private storage shapes; they never leave this module.
type OrganizationRow = (Uuid, String, OffsetDateTime, OffsetDateTime);
type MembershipRow = (
    Uuid,
    Uuid,
    Uuid,
    String,
    String,
    OffsetDateTime,
    OffsetDateTime,
);
macro_rules! select_memberships {
    ($rest:literal) => {
        concat!(
            "SELECT id, organization_id, user_id, email, role, created_at, updated_at
             FROM memberships ",
            $rest
        )
    };
}

fn to_organization(
    (id, name, created_at, updated_at): OrganizationRow,
) -> Result<Organization, OrganizationError> {
    Ok(Organization::rehydrate(
        OrganizationId::from_uuid(id),
        OrganizationName::new(&name).map_err(OrganizationError::infra)?,
        created_at,
        updated_at,
    ))
}

fn to_membership(
    (id, organization, user, email, role, created_at, updated_at): MembershipRow,
) -> Membership {
    Membership::rehydrate(
        MembershipId::from_uuid(id),
        OrganizationId::from_uuid(organization),
        UserId::from_uuid(user),
        email,
        MemberRole::from_name(&role),
        created_at,
        updated_at,
    )
}

fn to_view(row: MembershipRow) -> MembershipView {
    MembershipView::from(&to_membership(row))
}

impl OrganizationPostgresRepository {
    pub fn new(pool: PgPool, outbox_wake: Arc<Notify>) -> Self {
        Self { pool, outbox_wake }
    }

    async fn begin(&self) -> Result<Transaction<'_, Postgres>, OrganizationError> {
        self.pool.begin().await.map_err(OrganizationError::infra)
    }

    async fn append_outbox(
        tx: &mut Transaction<'_, Postgres>,
        events: &[OrganizationEvent],
    ) -> Result<(), OrganizationError> {
        for e in to_envelopes(events) {
            sqlx::query(
                "INSERT INTO outbox (id, name, payload, correlation_id, traceparent)
                 VALUES ($1, $2, $3, $4, $5)",
            )
            .bind(e.id)
            .bind(e.name)
            .bind(e.payload)
            .bind(e.correlation_id)
            .bind(e.traceparent)
            .execute(&mut **tx)
            .await
            .map_err(OrganizationError::infra)?;
        }
        Ok(())
    }

    async fn commit(&self, tx: Transaction<'_, Postgres>) -> Result<(), OrganizationError> {
        tx.commit().await.map_err(OrganizationError::infra)?;
        self.outbox_wake.notify_waiters();
        Ok(())
    }

    /// FOR UPDATE: concurrent writers queue on this row.
    async fn lock(
        tx: &mut Transaction<'_, Postgres>,
        id: OrganizationId,
    ) -> Result<Organization, OrganizationError> {
        let row: Option<OrganizationRow> = sqlx::query_as(
            "SELECT id, name, created_at, updated_at FROM organizations WHERE id = $1 FOR UPDATE",
        )
        .bind(id.as_uuid())
        .fetch_optional(&mut **tx)
        .await
        .map_err(OrganizationError::infra)?;
        to_organization(row.ok_or(OrganizationError::NotFound)?)
    }

    /// The membership, and whether anyone else manages the organization.
    async fn lock_membership(
        tx: &mut Transaction<'_, Postgres>,
        member: &Member,
        id: MembershipId,
    ) -> Result<(Membership, bool), OrganizationError> {
        Self::lock(tx, member.organization).await?;
        let row: Option<MembershipRow> = sqlx::query_as(select_memberships!(
            "WHERE id = $1 AND organization_id = $2"
        ))
        .bind(id.as_uuid())
        .bind(member.organization.as_uuid())
        .fetch_optional(&mut **tx)
        .await
        .map_err(OrganizationError::infra)?;
        let membership = to_membership(row.ok_or(OrganizationError::MembershipNotFound)?);
        let others: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM memberships
             WHERE organization_id = $1 AND role = 'manager' AND id <> $2",
        )
        .bind(member.organization.as_uuid())
        .bind(id.as_uuid())
        .fetch_one(&mut **tx)
        .await
        .map_err(OrganizationError::infra)?;
        Ok((membership, others > 0))
    }

    async fn insert_membership(
        tx: &mut Transaction<'_, Postgres>,
        membership: &Membership,
    ) -> Result<(), OrganizationError> {
        sqlx::query(
            "INSERT INTO memberships
                 (id, organization_id, user_id, email, role, created_at, updated_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(membership.id().as_uuid())
        .bind(membership.organization().as_uuid())
        .bind(membership.user().as_uuid())
        .bind(membership.email())
        .bind(membership.role().as_str())
        .bind(membership.created_at())
        .bind(membership.updated_at())
        .execute(&mut **tx)
        .await
        .map_err(|e| match e.as_database_error() {
            Some(db) if db.is_unique_violation() => {
                // The message names the constraint.
                if db
                    .message()
                    .contains("memberships_organization_id_user_id_key")
                {
                    OrganizationError::AlreadyMember
                } else {
                    OrganizationError::MembershipAlreadyExists
                }
            }
            _ => OrganizationError::infra(e),
        })?;
        Ok(())
    }
}

#[async_trait]
impl OrganizationRepository for OrganizationPostgresRepository {
    async fn add(
        &self,
        organization: &Organization,
        manager: &Membership,
        events: &[OrganizationEvent],
    ) -> Result<(), OrganizationError> {
        let mut tx = self.begin().await?;
        sqlx::query(
            "INSERT INTO organizations (id, name, created_at, updated_at)
             VALUES ($1, $2, $3, $4)",
        )
        .bind(organization.id().as_uuid())
        .bind(organization.name().as_str())
        .bind(organization.created_at())
        .bind(organization.updated_at())
        .execute(&mut *tx)
        .await
        .map_err(|e| match e.as_database_error() {
            Some(db) if db.is_unique_violation() => OrganizationError::AlreadyExists,
            _ => OrganizationError::infra(e),
        })?;
        Self::insert_membership(&mut tx, manager).await?;
        Self::append_outbox(&mut tx, events).await?;
        self.commit(tx).await
    }

    async fn member(&self, id: OrganizationId, actor: &Actor) -> Result<Member, OrganizationError> {
        let row: Option<(Option<Uuid>, Option<String>)> = sqlx::query_as(
            "SELECT m.id, m.role FROM organizations o
             LEFT JOIN memberships m ON m.organization_id = o.id AND m.user_id = $1
             WHERE o.id = $2",
        )
        .bind(actor.id.as_uuid())
        .bind(id.as_uuid())
        .fetch_optional(&self.pool)
        .await
        .map_err(OrganizationError::infra)?;
        let (membership, role) = row.ok_or(OrganizationError::NotFound)?;
        let stored = membership
            .zip(role)
            .map(|(id, role)| (MembershipId::from_uuid(id), MemberRole::from_name(&role)));
        Member::resolve(id, actor, stored)
    }

    async fn update(
        &self,
        member: &Member,
        f: OrganizationUpdateFn<'_>,
    ) -> Result<Organization, OrganizationError> {
        let mut tx = self.begin().await?;
        let mut organization = Self::lock(&mut tx, member.organization).await?;
        let events = f(&mut organization)?;
        sqlx::query("UPDATE organizations SET name = $1, updated_at = $2 WHERE id = $3")
            .bind(organization.name().as_str())
            .bind(organization.updated_at())
            .bind(organization.id().as_uuid())
            .execute(&mut *tx)
            .await
            .map_err(OrganizationError::infra)?;
        Self::append_outbox(&mut tx, &events).await?;
        self.commit(tx).await?;
        Ok(organization)
    }

    async fn add_membership(
        &self,
        membership: &Membership,
        events: &[OrganizationEvent],
    ) -> Result<(), OrganizationError> {
        let mut tx = self.begin().await?;
        Self::insert_membership(&mut tx, membership).await?;
        Self::append_outbox(&mut tx, events).await?;
        self.commit(tx).await
    }

    async fn organization_of(&self, id: MembershipId) -> Result<OrganizationId, OrganizationError> {
        let found: Option<Uuid> =
            sqlx::query_scalar("SELECT organization_id FROM memberships WHERE id = $1")
                .bind(id.as_uuid())
                .fetch_optional(&self.pool)
                .await
                .map_err(OrganizationError::infra)?;
        found
            .map(OrganizationId::from_uuid)
            .ok_or(OrganizationError::MembershipNotFound)
    }

    async fn update_membership(
        &self,
        member: &Member,
        id: MembershipId,
        f: MembershipUpdateFn<'_>,
    ) -> Result<Membership, OrganizationError> {
        let mut tx = self.begin().await?;
        let (mut membership, others_manage) = Self::lock_membership(&mut tx, member, id).await?;
        let events = f(&mut membership, others_manage)?;
        sqlx::query("UPDATE memberships SET role = $1, updated_at = $2 WHERE id = $3")
            .bind(membership.role().as_str())
            .bind(membership.updated_at())
            .bind(id.as_uuid())
            .execute(&mut *tx)
            .await
            .map_err(OrganizationError::infra)?;
        Self::append_outbox(&mut tx, &events).await?;
        self.commit(tx).await?;
        Ok(membership)
    }

    async fn remove_membership(
        &self,
        member: &Member,
        id: MembershipId,
        f: MembershipRemoveFn<'_>,
    ) -> Result<(), OrganizationError> {
        let mut tx = self.begin().await?;
        let (membership, others_manage) = Self::lock_membership(&mut tx, member, id).await?;
        let events = f(&membership, others_manage)?;
        sqlx::query("DELETE FROM memberships WHERE id = $1")
            .bind(id.as_uuid())
            .execute(&mut *tx)
            .await
            .map_err(OrganizationError::infra)?;
        Self::append_outbox(&mut tx, &events).await?;
        self.commit(tx).await
    }
}

#[async_trait]
impl OrganizationReadModel for OrganizationPostgresRepository {
    async fn organizations_of(
        &self,
        actor: &Actor,
        page: PageRequest,
    ) -> Result<Page<OrganizationView>, OrganizationError> {
        let after = page.after();
        let rows: Vec<(Uuid, String, OffsetDateTime, OffsetDateTime, String)> =
            if actor.role == Role::Admin {
                sqlx::query_as(
                    "SELECT id, name, created_at, updated_at, 'manager' FROM organizations
                 WHERE (created_at, id) < ($1, $2)
                 ORDER BY created_at DESC, id DESC LIMIT $3",
                )
            } else {
                sqlx::query_as(
                    "SELECT o.id, o.name, o.created_at, o.updated_at, m.role
                 FROM memberships m JOIN organizations o ON o.id = m.organization_id
                 WHERE m.user_id = $1 AND (o.created_at, o.id) < ($2, $3)
                 ORDER BY o.created_at DESC, o.id DESC LIMIT $4",
                )
                .bind(actor.id.as_uuid())
            }
            .bind(after.at)
            .bind(after.id)
            .bind(i64::from(page.fetch()))
            .fetch_all(&self.pool)
            .await
            .map_err(OrganizationError::infra)?;
        let organizations = rows
            .into_iter()
            .map(|(id, name, created_at, updated_at, role)| {
                let organization = to_organization((id, name, created_at, updated_at))?;
                let role = MemberRole::from_name(&role);
                Ok(OrganizationView::new(&organization, role))
            })
            .collect::<Result<_, OrganizationError>>()?;
        Ok(Page::from_fetched(page, organizations, |o| Cursor {
            at: o.created_at,
            id: o.id.as_uuid(),
        }))
    }

    async fn organization(&self, member: &Member) -> Result<OrganizationView, OrganizationError> {
        let row: Option<OrganizationRow> = sqlx::query_as(
            "SELECT id, name, created_at, updated_at FROM organizations WHERE id = $1",
        )
        .bind(member.organization.as_uuid())
        .fetch_optional(&self.pool)
        .await
        .map_err(OrganizationError::infra)?;
        let organization = to_organization(row.ok_or(OrganizationError::NotFound)?)?;
        Ok(OrganizationView::new(&organization, member.role))
    }

    async fn memberships(
        &self,
        member: &Member,
        page: PageRequest,
    ) -> Result<Page<MembershipView>, OrganizationError> {
        let after = page.after();
        let rows: Vec<MembershipRow> = sqlx::query_as(select_memberships!(
            "WHERE organization_id = $1 AND (created_at, id) < ($2, $3)
             ORDER BY created_at DESC, id DESC LIMIT $4"
        ))
        .bind(member.organization.as_uuid())
        .bind(after.at)
        .bind(after.id)
        .bind(i64::from(page.fetch()))
        .fetch_all(&self.pool)
        .await
        .map_err(OrganizationError::infra)?;
        let memberships = rows.into_iter().map(to_view).collect();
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
        let row: Option<MembershipRow> = sqlx::query_as(select_memberships!(
            "WHERE id = $1 AND organization_id = $2"
        ))
        .bind(id.as_uuid())
        .bind(member.organization.as_uuid())
        .fetch_optional(&self.pool)
        .await
        .map_err(OrganizationError::infra)?;
        Ok(to_view(row.ok_or(OrganizationError::MembershipNotFound)?))
    }

    async fn memberships_by_id(
        &self,
        ids: &[MembershipId],
    ) -> Result<Vec<MembershipView>, OrganizationError> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let mut query = QueryBuilder::new(select_memberships!("WHERE id IN ("));
        let mut list = query.separated(", ");
        for id in ids {
            list.push_bind(id.as_uuid());
        }
        query.push(")");
        let rows: Vec<MembershipRow> = query
            .build_query_as()
            .fetch_all(&self.pool)
            .await
            .map_err(OrganizationError::infra)?;
        Ok(rows.into_iter().map(to_view).collect())
    }
}
