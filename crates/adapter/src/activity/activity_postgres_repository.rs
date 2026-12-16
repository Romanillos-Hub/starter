//! Postgres repository and read model: the same contract as SQLite's,
//! written separately so it can use Postgres types and row locks.
use std::sync::Arc;

use async_trait::async_trait;
use sqlx::{PgPool, Postgres, QueryBuilder, Transaction};
use time::OffsetDateTime;
use tokio::sync::Notify;
use uuid::Uuid;

use app::{
    io::{ActivityView, SignUpView},
    query::{ActivityReadModel, ActivitySort},
};
use common::{
    messaging::to_envelopes,
    paginate::{Cursor, Page, PageRequest, SortKey, SortedCursor, SortedRequest, sort_text},
};
use domain::{
    Actor, UserId,
    activity::{
        Activity, ActivityError, ActivityEvent, ActivityId, ActivityRecord, ActivityRepository,
        ActivityState, ActivityTitle, ActivityUpdateFn, CancellationReason, Held, Places, Schedule,
        SignUp, SignUpFn, SignUpId, SignUpUpdateFn,
    },
    organization::{Member, MembershipId, OrganizationId},
};

pub struct ActivityPostgresRepository {
    pool: PgPool,
    /// Pinged after each commit so the outbox dispatcher runs immediately
    /// instead of waiting for its next poll.
    outbox_wake: Arc<Notify>,
}

/// Private storage shapes; they never leave this module.
#[derive(sqlx::FromRow)]
struct ActivityRow {
    id: Uuid,
    organization_id: Uuid,
    title: String,
    starts_at: OffsetDateTime,
    ends_at: Option<OffsetDateTime>,
    places: i64,
    places_taken: i64,
    leader_id: Option<Uuid>,
    state: String,
    cancellation_reason: Option<String>,
    created_at: OffsetDateTime,
    updated_at: OffsetDateTime,
}

#[derive(sqlx::FromRow)]
struct SignUpRow {
    id: Uuid,
    organization_id: Uuid,
    activity_id: Uuid,
    participant_id: Uuid,
    user_id: Uuid,
    state: String,
    created_at: OffsetDateTime,
    updated_at: OffsetDateTime,
}

macro_rules! select_activities {
    ($rest:literal) => {
        concat!(
            "SELECT id, organization_id, title, starts_at, ends_at, places, places_taken,
                    leader_id, state, cancellation_reason, created_at, updated_at
             FROM activities ",
            $rest
        )
    };
}

macro_rules! select_sign_ups {
    ($rest:literal) => {
        concat!(
            "SELECT id, organization_id, activity_id, participant_id, user_id, state,
                    created_at, updated_at
             FROM sign_ups ",
            $rest
        )
    };
}

impl TryFrom<ActivityRow> for Activity {
    type Error = ActivityError;

    fn try_from(row: ActivityRow) -> Result<Self, ActivityError> {
        let number = |n: i64| u32::try_from(n).map_err(ActivityError::infra);
        let ends_at = row.ends_at;
        Ok(Self::rehydrate(ActivityRecord {
            id: ActivityId::from_uuid(row.id),
            organization: OrganizationId::from_uuid(row.organization_id),
            title: ActivityTitle::new(&row.title).map_err(ActivityError::infra)?,
            schedule: Schedule::new(row.starts_at, ends_at).map_err(ActivityError::infra)?,
            places: Places::new(number(row.places)?).map_err(ActivityError::infra)?,
            places_taken: number(row.places_taken)?,
            leader: row.leader_id.map(MembershipId::from_uuid),
            state: row.state.parse()?,
            cancellation_reason: row
                .cancellation_reason
                .map(|reason| CancellationReason::new(&reason))
                .transpose()
                .map_err(ActivityError::infra)?,
            created_at: row.created_at,
            updated_at: row.updated_at,
        }))
    }
}

impl TryFrom<SignUpRow> for SignUp {
    type Error = ActivityError;

    fn try_from(row: SignUpRow) -> Result<Self, ActivityError> {
        Ok(Self {
            id: SignUpId::from_uuid(row.id),
            organization: OrganizationId::from_uuid(row.organization_id),
            activity: ActivityId::from_uuid(row.activity_id),
            participant: MembershipId::from_uuid(row.participant_id),
            user: UserId::from_uuid(row.user_id),
            state: row.state.parse()?,
            created_at: row.created_at,
            updated_at: row.updated_at,
        })
    }
}

fn activity_view(row: ActivityRow) -> Result<ActivityView, ActivityError> {
    Activity::try_from(row).map(|activity| ActivityView::from(&activity))
}

fn sign_up_page(
    page: PageRequest,
    rows: Vec<SignUpRow>,
) -> Result<Page<SignUpView>, ActivityError> {
    let sign_ups = rows
        .into_iter()
        .map(|row| SignUp::try_from(row).map(|sign_up| SignUpView::from(&sign_up)))
        .collect::<Result<_, _>>()?;
    Ok(Page::from_fetched(page, sign_ups, |s: &SignUpView| {
        Cursor {
            at: s.created_at,
            id: s.id.as_uuid(),
        }
    }))
}

/// What an activity is ordered by: the same values as in the columns.
fn position(field: ActivitySort, activity: &ActivityView) -> (SortKey, Uuid) {
    let key = match field {
        ActivitySort::StartsAt => SortKey::Time(activity.starts_at),
        ActivitySort::Title => SortKey::Text(sort_text(&activity.title)),
    };
    (key, activity.id.as_uuid())
}

impl ActivityPostgresRepository {
    pub fn new(pool: PgPool, outbox_wake: Arc<Notify>) -> Self {
        Self { pool, outbox_wake }
    }

    async fn begin(&self) -> Result<Transaction<'_, Postgres>, ActivityError> {
        self.pool.begin().await.map_err(ActivityError::infra)
    }

    async fn append_outbox(
        tx: &mut Transaction<'_, Postgres>,
        events: &[ActivityEvent],
    ) -> Result<(), ActivityError> {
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
            .map_err(ActivityError::infra)?;
        }
        Ok(())
    }

    async fn commit(&self, tx: Transaction<'_, Postgres>) -> Result<(), ActivityError> {
        tx.commit().await.map_err(ActivityError::infra)?;
        self.outbox_wake.notify_waiters();
        Ok(())
    }

    /// FOR UPDATE: concurrent writers queue on this row.
    async fn lock(
        tx: &mut Transaction<'_, Postgres>,
        member: &Member,
        id: ActivityId,
    ) -> Result<Activity, ActivityError> {
        let row: Option<ActivityRow> = sqlx::query_as(select_activities!(
            "WHERE id = $1 AND organization_id = $2 FOR UPDATE"
        ))
        .bind(id.as_uuid())
        .bind(member.organization.as_uuid())
        .fetch_optional(&mut **tx)
        .await
        .map_err(ActivityError::infra)?;
        Activity::try_from(row.ok_or(ActivityError::NotFound)?)
    }

    async fn save(
        tx: &mut Transaction<'_, Postgres>,
        activity: &Activity,
    ) -> Result<(), ActivityError> {
        let schedule = activity.schedule();
        sqlx::query(
            "UPDATE activities SET title = $1, title_sort = $2, starts_at = $3, ends_at = $4,
                 places = $5, places_taken = $6, leader_id = $7, state = $8,
                 cancellation_reason = $9, updated_at = $10
             WHERE id = $11",
        )
        .bind(activity.title().as_str())
        .bind(sort_text(activity.title().as_str()))
        .bind(schedule.starts_at())
        .bind(schedule.ends_at())
        .bind(i64::from(activity.places().get()))
        .bind(i64::from(activity.places_taken()))
        .bind(activity.leader().map(|id| id.as_uuid()))
        .bind(activity.state().as_str())
        .bind(
            activity
                .cancellation_reason()
                .map(CancellationReason::as_str),
        )
        .bind(activity.updated_at())
        .bind(activity.id().as_uuid())
        .execute(&mut **tx)
        .await
        .map_err(ActivityError::infra)?;
        Ok(())
    }

    async fn insert_sign_up(
        tx: &mut Transaction<'_, Postgres>,
        sign_up: &SignUp,
    ) -> Result<(), ActivityError> {
        sqlx::query(
            "INSERT INTO sign_ups (id, organization_id, activity_id, participant_id, user_id,
                 state, created_at, updated_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(sign_up.id.as_uuid())
        .bind(sign_up.organization.as_uuid())
        .bind(sign_up.activity.as_uuid())
        .bind(sign_up.participant.as_uuid())
        .bind(sign_up.user.as_uuid())
        .bind(sign_up.state.as_str())
        .bind(sign_up.created_at)
        .bind(sign_up.updated_at)
        .execute(&mut **tx)
        .await
        .map_err(|e| match e.as_database_error() {
            Some(db) if db.is_unique_violation() => {
                // The message names the constraint.
                if db.message().contains("sign_ups_one_per_person") {
                    ActivityError::AlreadySignedUp
                } else {
                    ActivityError::SignUpAlreadyExists
                }
            }
            _ => ActivityError::infra(e),
        })?;
        Ok(())
    }
}

#[async_trait]
impl ActivityRepository for ActivityPostgresRepository {
    async fn add(
        &self,
        activity: &Activity,
        events: &[ActivityEvent],
    ) -> Result<(), ActivityError> {
        let mut tx = self.begin().await?;
        let schedule = activity.schedule();
        sqlx::query(
            "INSERT INTO activities (id, organization_id, title, title_sort, starts_at, ends_at,
                 places, places_taken, leader_id, state, cancellation_reason, created_at,
                 updated_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)",
        )
        .bind(activity.id().as_uuid())
        .bind(activity.organization().as_uuid())
        .bind(activity.title().as_str())
        .bind(sort_text(activity.title().as_str()))
        .bind(schedule.starts_at())
        .bind(schedule.ends_at())
        .bind(i64::from(activity.places().get()))
        .bind(i64::from(activity.places_taken()))
        .bind(activity.leader().map(|id| id.as_uuid()))
        .bind(activity.state().as_str())
        .bind(
            activity
                .cancellation_reason()
                .map(CancellationReason::as_str),
        )
        .bind(activity.created_at())
        .bind(activity.updated_at())
        .execute(&mut *tx)
        .await
        .map_err(|e| match e.as_database_error() {
            Some(db) if db.is_unique_violation() => ActivityError::AlreadyExists,
            _ => ActivityError::infra(e),
        })?;
        Self::append_outbox(&mut tx, events).await?;
        self.commit(tx).await
    }

    async fn organization_of(&self, id: ActivityId) -> Result<OrganizationId, ActivityError> {
        let found: Option<Uuid> =
            sqlx::query_scalar("SELECT organization_id FROM activities WHERE id = $1")
                .bind(id.as_uuid())
                .fetch_optional(&self.pool)
                .await
                .map_err(ActivityError::infra)?;
        found
            .map(OrganizationId::from_uuid)
            .ok_or(ActivityError::NotFound)
    }

    async fn update(
        &self,
        member: &Member,
        id: ActivityId,
        f: ActivityUpdateFn<'_>,
    ) -> Result<Activity, ActivityError> {
        let mut tx = self.begin().await?;
        let mut activity = Self::lock(&mut tx, member, id).await?;
        activity.must_be_visible(member)?;
        let events = f(&mut activity)?;
        Self::save(&mut tx, &activity).await?;
        Self::append_outbox(&mut tx, &events).await?;
        self.commit(tx).await?;
        Ok(activity)
    }

    async fn sign_up(
        &self,
        member: &Member,
        id: ActivityId,
        f: SignUpFn<'_>,
    ) -> Result<SignUp, ActivityError> {
        let mut tx = self.begin().await?;
        let mut activity = Self::lock(&mut tx, member, id).await?;
        let (sign_up, events) = f(&mut activity)?;
        Self::insert_sign_up(&mut tx, &sign_up).await?;
        Self::save(&mut tx, &activity).await?;
        Self::append_outbox(&mut tx, &events).await?;
        self.commit(tx).await?;
        Ok(sign_up)
    }

    async fn organization_of_sign_up(&self, id: SignUpId) -> Result<OrganizationId, ActivityError> {
        let found: Option<Uuid> =
            sqlx::query_scalar("SELECT organization_id FROM sign_ups WHERE id = $1")
                .bind(id.as_uuid())
                .fetch_optional(&self.pool)
                .await
                .map_err(ActivityError::infra)?;
        found
            .map(OrganizationId::from_uuid)
            .ok_or(ActivityError::SignUpNotFound)
    }

    async fn update_sign_up(
        &self,
        member: &Member,
        id: SignUpId,
        f: SignUpUpdateFn<'_>,
    ) -> Result<SignUp, ActivityError> {
        let mut tx = self.begin().await?;
        // The activity first, as `sign_up` does: its lock is the one that
        // orders every change of its sign-ups, so they are read after it.
        let activity: Option<Uuid> = sqlx::query_scalar(
            "SELECT activity_id FROM sign_ups WHERE id = $1 AND organization_id = $2",
        )
        .bind(id.as_uuid())
        .bind(member.organization.as_uuid())
        .fetch_optional(&mut *tx)
        .await
        .map_err(ActivityError::infra)?;
        let activity = ActivityId::from_uuid(activity.ok_or(ActivityError::SignUpNotFound)?);
        let mut activity = Self::lock(&mut tx, member, activity).await?;
        let row: SignUpRow = sqlx::query_as(select_sign_ups!("WHERE id = $1"))
            .bind(id.as_uuid())
            .fetch_one(&mut *tx)
            .await
            .map_err(ActivityError::infra)?;
        let mut sign_up = SignUp::try_from(row)?;
        sign_up.must_be_visible(member)?;
        let events = f(&mut sign_up, &mut activity)?;
        sqlx::query("UPDATE sign_ups SET state = $1, updated_at = $2 WHERE id = $3")
            .bind(sign_up.state.as_str())
            .bind(sign_up.updated_at)
            .bind(id.as_uuid())
            .execute(&mut *tx)
            .await
            .map_err(ActivityError::infra)?;
        Self::save(&mut tx, &activity).await?;
        Self::append_outbox(&mut tx, &events).await?;
        self.commit(tx).await?;
        Ok(sign_up)
    }

    async fn held_by(
        &self,
        membership: MembershipId,
        now: OffsetDateTime,
    ) -> Result<Held, ActivityError> {
        let leads: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM activities WHERE leader_id = $1 AND state <> 'cancelled'",
        )
        .bind(membership.as_uuid())
        .fetch_all(&self.pool)
        .await
        .map_err(ActivityError::infra)?;
        let sign_ups: Vec<Uuid> = sqlx::query_scalar(
            "SELECT s.id FROM sign_ups s JOIN activities a ON a.id = s.activity_id
             WHERE s.participant_id = $1 AND s.state = 'confirmed' AND a.starts_at > $2",
        )
        .bind(membership.as_uuid())
        .bind(now)
        .fetch_all(&self.pool)
        .await
        .map_err(ActivityError::infra)?;
        Ok(Held {
            leads: leads.into_iter().map(ActivityId::from_uuid).collect(),
            sign_ups: sign_ups.into_iter().map(SignUpId::from_uuid).collect(),
        })
    }
}

#[async_trait]
impl ActivityReadModel for ActivityPostgresRepository {
    async fn activities(
        &self,
        member: &Member,
        state: Option<ActivityState>,
        page: &SortedRequest<ActivitySort>,
    ) -> Result<Page<ActivityView, SortedCursor>, ActivityError> {
        // Only these words reach the SQL as text; every value is bound.
        let sort = page.sort();
        let column = match sort.field {
            ActivitySort::StartsAt => "starts_at",
            ActivitySort::Title => "title_sort",
        };
        let (than, direction) = if sort.descending {
            ("<", "DESC")
        } else {
            (">", "ASC")
        };
        let mut query = QueryBuilder::new(select_activities!("WHERE organization_id = "));
        query.push_bind(member.organization.as_uuid());
        if !member.manages() {
            query.push(" AND state <> 'draft'");
        }
        if let Some(state) = state {
            query.push(" AND state = ").push_bind(state.as_str());
        }
        if let Some(after) = page.after() {
            query.push(format!(" AND ({column}, id) {than} ("));
            match &after.key {
                SortKey::Time(at) => query.push_bind(*at),
                SortKey::Text(text) => query.push_bind(text.clone()),
            };
            query.push(", ").push_bind(after.id).push(")");
        }
        query.push(format!(
            " ORDER BY {column} {direction}, id {direction} LIMIT "
        ));
        query.push_bind(i64::from(page.fetch()));
        let rows: Vec<ActivityRow> = query
            .build_query_as()
            .fetch_all(&self.pool)
            .await
            .map_err(ActivityError::infra)?;
        let activities = rows
            .into_iter()
            .map(activity_view)
            .collect::<Result<_, _>>()?;
        Ok(page.page(activities, position))
    }

    async fn activity(
        &self,
        member: &Member,
        id: ActivityId,
    ) -> Result<ActivityView, ActivityError> {
        let row: Option<ActivityRow> =
            sqlx::query_as(select_activities!("WHERE id = $1 AND organization_id = $2"))
                .bind(id.as_uuid())
                .bind(member.organization.as_uuid())
                .fetch_optional(&self.pool)
                .await
                .map_err(ActivityError::infra)?;
        let activity = Activity::try_from(row.ok_or(ActivityError::NotFound)?)?;
        activity.must_be_visible(member)?;
        Ok(ActivityView::from(&activity))
    }

    async fn activities_by_id(
        &self,
        ids: &[ActivityId],
    ) -> Result<Vec<ActivityView>, ActivityError> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let mut query = QueryBuilder::new(select_activities!("WHERE id IN ("));
        let mut list = query.separated(", ");
        for id in ids {
            list.push_bind(id.as_uuid());
        }
        query.push(")");
        let rows: Vec<ActivityRow> = query
            .build_query_as()
            .fetch_all(&self.pool)
            .await
            .map_err(ActivityError::infra)?;
        rows.into_iter().map(activity_view).collect()
    }

    async fn sign_ups_of(
        &self,
        actor: &Actor,
        page: PageRequest,
    ) -> Result<Page<SignUpView>, ActivityError> {
        let after = page.after();
        let rows: Vec<SignUpRow> = sqlx::query_as(select_sign_ups!(
            "WHERE user_id = $1 AND (created_at, id) < ($2, $3)
                 AND EXISTS (SELECT 1 FROM memberships m WHERE m.id = participant_id)
             ORDER BY created_at DESC, id DESC LIMIT $4"
        ))
        .bind(actor.id.as_uuid())
        .bind(after.at)
        .bind(after.id)
        .bind(i64::from(page.fetch()))
        .fetch_all(&self.pool)
        .await
        .map_err(ActivityError::infra)?;
        sign_up_page(page, rows)
    }

    async fn sign_ups_for(
        &self,
        member: &Member,
        activity: ActivityId,
        page: PageRequest,
    ) -> Result<Page<SignUpView>, ActivityError> {
        let after = page.after();
        let mut query = QueryBuilder::new(select_sign_ups!("WHERE activity_id = "));
        query
            .push_bind(activity.as_uuid())
            .push(" AND organization_id = ")
            .push_bind(member.organization.as_uuid());
        if !member.manages() {
            query
                .push(" AND user_id = ")
                .push_bind(member.user.as_uuid());
        }
        query
            .push(" AND (created_at, id) < (")
            .push_bind(after.at)
            .push(", ")
            .push_bind(after.id)
            .push(") ORDER BY created_at DESC, id DESC LIMIT ")
            .push_bind(i64::from(page.fetch()));
        let rows: Vec<SignUpRow> = query
            .build_query_as()
            .fetch_all(&self.pool)
            .await
            .map_err(ActivityError::infra)?;
        sign_up_page(page, rows)
    }

    async fn sign_up(&self, member: &Member, id: SignUpId) -> Result<SignUpView, ActivityError> {
        let row: Option<SignUpRow> = sqlx::query_as(select_sign_ups!("WHERE id = $1"))
            .bind(id.as_uuid())
            .fetch_optional(&self.pool)
            .await
            .map_err(ActivityError::infra)?;
        let sign_up = SignUp::try_from(row.ok_or(ActivityError::SignUpNotFound)?)?;
        sign_up.must_be_visible(member)?;
        Ok(SignUpView::from(&sign_up))
    }
}
