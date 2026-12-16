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

pub struct ActivityLibsqlRepository {
    db: Arc<libsql::Database>,
    /// Pinged after each commit so the outbox dispatcher runs immediately
    /// instead of waiting for its next poll.
    outbox_wake: Arc<Notify>,
}

/// Fixed width (always six fraction digits, always `Z`), so text order is
/// time order. Same format as `SQLite`.
const TIMESTAMP: &[BorrowedFormatItem<'static>] =
    format_description!("[year]-[month]-[day]T[hour]:[minute]:[second].[subsecond digits:6]Z");

fn to_text(t: OffsetDateTime) -> Result<String, ActivityError> {
    t.to_offset(time::UtcOffset::UTC)
        .format(TIMESTAMP)
        .map_err(ActivityError::infra)
}

fn blob(id: Uuid) -> Vec<u8> {
    id.as_bytes().to_vec()
}

/// Typed reads of one row, by column position.
struct Columns(libsql::Row);

impl Columns {
    fn uuid(&self, column: i32) -> Result<Uuid, ActivityError> {
        let bytes: Vec<u8> = self.0.get(column).map_err(ActivityError::infra)?;
        Uuid::from_slice(&bytes).map_err(ActivityError::infra)
    }
    fn text(&self, column: i32) -> Result<String, ActivityError> {
        self.0.get(column).map_err(ActivityError::infra)
    }
    fn time(&self, column: i32) -> Result<OffsetDateTime, ActivityError> {
        Ok(PrimitiveDateTime::parse(&self.text(column)?, TIMESTAMP)
            .map_err(ActivityError::infra)?
            .assume_utc())
    }
    fn optional_text(&self, column: i32) -> Result<Option<String>, ActivityError> {
        self.0.get(column).map_err(ActivityError::infra)
    }
    fn optional_time(&self, column: i32) -> Result<Option<OffsetDateTime>, ActivityError> {
        match self.optional_text(column)? {
            Some(_) => self.time(column).map(Some),
            None => Ok(None),
        }
    }
    fn optional_uuid(&self, column: i32) -> Result<Option<Uuid>, ActivityError> {
        let bytes: Option<Vec<u8>> = self.0.get(column).map_err(ActivityError::infra)?;
        bytes
            .map(|bytes| Uuid::from_slice(&bytes))
            .transpose()
            .map_err(ActivityError::infra)
    }
    fn number(&self, column: i32) -> Result<u32, ActivityError> {
        let number: i64 = self.0.get(column).map_err(ActivityError::infra)?;
        u32::try_from(number).map_err(ActivityError::infra)
    }
}

async fn fetch_all(
    conn: &Connection,
    sql: &str,
    params: impl libsql::params::IntoParams,
) -> Result<Vec<Columns>, ActivityError> {
    let mut rows = conn
        .query(sql, params)
        .await
        .map_err(ActivityError::infra)?;
    let mut out = Vec::new();
    while let Some(row) = rows.next().await.map_err(ActivityError::infra)? {
        out.push(Columns(row));
    }
    Ok(out)
}

async fn fetch_one(
    conn: &Connection,
    sql: &str,
    params: impl libsql::params::IntoParams,
) -> Result<Option<Columns>, ActivityError> {
    Ok(fetch_all(conn, sql, params).await?.into_iter().next())
}

/// `?1, ?2, ...`: as many as ids.
fn placeholders(count: usize) -> String {
    let all: Vec<_> = (1..=count).map(|n| format!("?{n}")).collect();
    all.join(", ")
}

impl ActivityLibsqlRepository {
    pub fn new(db: Arc<libsql::Database>, outbox_wake: Arc<Notify>) -> Self {
        Self { db, outbox_wake }
    }

    fn conn(&self) -> Result<Connection, ActivityError> {
        self.db.connect().map_err(ActivityError::infra)
    }

    async fn begin(&self) -> Result<Transaction, ActivityError> {
        self.conn()?
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .await
            .map_err(ActivityError::infra)
    }

    /// Commit on `Ok`, roll back on `Err`. Explicit, because dropping a
    /// remote transaction only rolls back on a best-effort background task.
    async fn finish<T>(
        &self,
        tx: Transaction,
        result: Result<T, ActivityError>,
    ) -> Result<T, ActivityError> {
        match result {
            Ok(done) => {
                tx.commit().await.map_err(ActivityError::infra)?;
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
        events: &[ActivityEvent],
    ) -> Result<(), ActivityError> {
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
            .map_err(ActivityError::infra)?;
        }
        Ok(())
    }

    /// `BEGIN IMMEDIATE` already holds the lock.
    async fn load(
        conn: &Connection,
        member: &Member,
        id: ActivityId,
    ) -> Result<Activity, ActivityError> {
        fetch_one(
            conn,
            &format!("{ACTIVITIES} WHERE id = ?1 AND organization_id = ?2"),
            params![blob(id.as_uuid()), blob(member.organization.as_uuid())],
        )
        .await?
        .ok_or(ActivityError::NotFound)
        .and_then(|row| to_activity(&row))
    }

    async fn load_sign_up(
        conn: &Connection,
        member: &Member,
        id: SignUpId,
    ) -> Result<SignUp, ActivityError> {
        let sign_up = fetch_one(
            conn,
            &format!("{SIGN_UPS} WHERE id = ?1"),
            [blob(id.as_uuid())],
        )
        .await?
        .ok_or(ActivityError::SignUpNotFound)
        .and_then(|row| to_sign_up(&row))?;
        sign_up.must_be_visible(member)?;
        Ok(sign_up)
    }

    async fn save(tx: &Transaction, activity: &Activity) -> Result<(), ActivityError> {
        let schedule = activity.schedule();
        tx.execute(
            "UPDATE activities SET title = ?1, title_sort = ?2, starts_at = ?3, ends_at = ?4,
                 places = ?5, places_taken = ?6, leader_id = ?7, state = ?8,
                 cancellation_reason = ?9, updated_at = ?10
             WHERE id = ?11",
            params![
                activity.title().as_str(),
                sort_text(activity.title().as_str()),
                to_text(schedule.starts_at())?,
                schedule.ends_at().map(to_text).transpose()?,
                activity.places().get(),
                activity.places_taken(),
                activity.leader().map(|id| blob(id.as_uuid())),
                activity.state().as_str(),
                activity
                    .cancellation_reason()
                    .map(CancellationReason::as_str),
                to_text(activity.updated_at())?,
                blob(activity.id().as_uuid())
            ],
        )
        .await
        .map_err(ActivityError::infra)?;
        Ok(())
    }

    async fn insert(
        tx: &Transaction,
        activity: &Activity,
        events: &[ActivityEvent],
    ) -> Result<(), ActivityError> {
        let schedule = activity.schedule();
        tx.execute(
            "INSERT INTO activities (id, organization_id, title, title_sort, starts_at, ends_at,
                 places, places_taken, leader_id, state, cancellation_reason, created_at,
                 updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
            params![
                blob(activity.id().as_uuid()),
                blob(activity.organization().as_uuid()),
                activity.title().as_str(),
                sort_text(activity.title().as_str()),
                to_text(schedule.starts_at())?,
                schedule.ends_at().map(to_text).transpose()?,
                activity.places().get(),
                activity.places_taken(),
                activity.leader().map(|id| blob(id.as_uuid())),
                activity.state().as_str(),
                activity
                    .cancellation_reason()
                    .map(CancellationReason::as_str),
                to_text(activity.created_at())?,
                to_text(activity.updated_at())?
            ],
        )
        .await
        .map_err(|e| {
            // Hrana reports SQLite's message; there is no typed code.
            if e.to_string().contains("UNIQUE constraint failed") {
                ActivityError::AlreadyExists
            } else {
                ActivityError::infra(e)
            }
        })?;
        Self::append_outbox(tx, events).await
    }

    async fn change(
        tx: &Transaction,
        member: &Member,
        id: ActivityId,
        f: ActivityUpdateFn<'_>,
    ) -> Result<Activity, ActivityError> {
        let mut activity = Self::load(tx, member, id).await?;
        activity.must_be_visible(member)?;
        let events = f(&mut activity)?;
        Self::save(tx, &activity).await?;
        Self::append_outbox(tx, &events).await?;
        Ok(activity)
    }

    async fn insert_sign_up(
        tx: &Transaction,
        member: &Member,
        id: ActivityId,
        f: SignUpFn<'_>,
    ) -> Result<SignUp, ActivityError> {
        let mut activity = Self::load(tx, member, id).await?;
        let (sign_up, events) = f(&mut activity)?;
        tx.execute(
            "INSERT INTO sign_ups (id, organization_id, activity_id, participant_id, user_id,
                 state, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                blob(sign_up.id.as_uuid()),
                blob(sign_up.organization.as_uuid()),
                blob(sign_up.activity.as_uuid()),
                blob(sign_up.participant.as_uuid()),
                blob(sign_up.user.as_uuid()),
                sign_up.state.as_str(),
                to_text(sign_up.created_at)?,
                to_text(sign_up.updated_at)?
            ],
        )
        .await
        .map_err(|e| {
            let message = e.to_string();
            if !message.contains("UNIQUE constraint failed") {
                ActivityError::infra(e)
            } else if message.contains("sign_ups.user_id") {
                ActivityError::AlreadySignedUp
            } else {
                ActivityError::SignUpAlreadyExists
            }
        })?;
        Self::save(tx, &activity).await?;
        Self::append_outbox(tx, &events).await?;
        Ok(sign_up)
    }

    async fn change_sign_up(
        tx: &Transaction,
        member: &Member,
        id: SignUpId,
        f: SignUpUpdateFn<'_>,
    ) -> Result<SignUp, ActivityError> {
        let mut sign_up = Self::load_sign_up(tx, member, id).await?;
        let mut activity = Self::load(tx, member, sign_up.activity).await?;
        let events = f(&mut sign_up, &mut activity)?;
        tx.execute(
            "UPDATE sign_ups SET state = ?1, updated_at = ?2 WHERE id = ?3",
            params![
                sign_up.state.as_str(),
                to_text(sign_up.updated_at)?,
                blob(id.as_uuid())
            ],
        )
        .await
        .map_err(ActivityError::infra)?;
        Self::save(tx, &activity).await?;
        Self::append_outbox(tx, &events).await?;
        Ok(sign_up)
    }
}

const ACTIVITIES: &str =
    "SELECT id, organization_id, title, starts_at, ends_at, places, places_taken,
            leader_id, state, cancellation_reason, created_at, updated_at
     FROM activities";

const SIGN_UPS: &str = "SELECT id, organization_id, activity_id, participant_id, user_id, state,
            created_at, updated_at
     FROM sign_ups";

/// From the columns of `ACTIVITIES`.
fn to_activity(row: &Columns) -> Result<Activity, ActivityError> {
    Ok(Activity::rehydrate(ActivityRecord {
        id: ActivityId::from_uuid(row.uuid(0)?),
        organization: OrganizationId::from_uuid(row.uuid(1)?),
        title: ActivityTitle::new(&row.text(2)?).map_err(ActivityError::infra)?,
        schedule: Schedule::new(row.time(3)?, row.optional_time(4)?)
            .map_err(ActivityError::infra)?,
        places: Places::new(row.number(5)?).map_err(ActivityError::infra)?,
        places_taken: row.number(6)?,
        leader: row.optional_uuid(7)?.map(MembershipId::from_uuid),
        state: row.text(8)?.parse()?,
        cancellation_reason: row
            .optional_text(9)?
            .map(|reason| CancellationReason::new(&reason))
            .transpose()
            .map_err(ActivityError::infra)?,
        created_at: row.time(10)?,
        updated_at: row.time(11)?,
    }))
}

/// From the columns of `SIGN_UPS`.
fn to_sign_up(row: &Columns) -> Result<SignUp, ActivityError> {
    Ok(SignUp {
        id: SignUpId::from_uuid(row.uuid(0)?),
        organization: OrganizationId::from_uuid(row.uuid(1)?),
        activity: ActivityId::from_uuid(row.uuid(2)?),
        participant: MembershipId::from_uuid(row.uuid(3)?),
        user: UserId::from_uuid(row.uuid(4)?),
        state: row.text(5)?.parse()?,
        created_at: row.time(6)?,
        updated_at: row.time(7)?,
    })
}

fn activity_view(row: &Columns) -> Result<ActivityView, ActivityError> {
    to_activity(row).map(|activity| ActivityView::from(&activity))
}

fn sign_up_page(page: PageRequest, rows: &[Columns]) -> Result<Page<SignUpView>, ActivityError> {
    let sign_ups = rows
        .iter()
        .map(|row| to_sign_up(row).map(|sign_up| SignUpView::from(&sign_up)))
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

#[async_trait]
impl ActivityRepository for ActivityLibsqlRepository {
    async fn add(
        &self,
        activity: &Activity,
        events: &[ActivityEvent],
    ) -> Result<(), ActivityError> {
        let tx = self.begin().await?;
        let result = Self::insert(&tx, activity, events).await;
        self.finish(tx, result).await
    }

    async fn organization_of(&self, id: ActivityId) -> Result<OrganizationId, ActivityError> {
        fetch_one(
            &self.conn()?,
            "SELECT organization_id FROM activities WHERE id = ?1",
            [blob(id.as_uuid())],
        )
        .await?
        .ok_or(ActivityError::NotFound)
        .and_then(|row| row.uuid(0).map(OrganizationId::from_uuid))
    }

    async fn update(
        &self,
        member: &Member,
        id: ActivityId,
        f: ActivityUpdateFn<'_>,
    ) -> Result<Activity, ActivityError> {
        let tx = self.begin().await?;
        let result = Self::change(&tx, member, id, f).await;
        self.finish(tx, result).await
    }

    async fn sign_up(
        &self,
        member: &Member,
        id: ActivityId,
        f: SignUpFn<'_>,
    ) -> Result<SignUp, ActivityError> {
        let tx = self.begin().await?;
        let result = Self::insert_sign_up(&tx, member, id, f).await;
        self.finish(tx, result).await
    }

    async fn organization_of_sign_up(&self, id: SignUpId) -> Result<OrganizationId, ActivityError> {
        fetch_one(
            &self.conn()?,
            "SELECT organization_id FROM sign_ups WHERE id = ?1",
            [blob(id.as_uuid())],
        )
        .await?
        .ok_or(ActivityError::SignUpNotFound)
        .and_then(|row| row.uuid(0).map(OrganizationId::from_uuid))
    }

    async fn update_sign_up(
        &self,
        member: &Member,
        id: SignUpId,
        f: SignUpUpdateFn<'_>,
    ) -> Result<SignUp, ActivityError> {
        let tx = self.begin().await?;
        let result = Self::change_sign_up(&tx, member, id, f).await;
        self.finish(tx, result).await
    }

    async fn held_by(
        &self,
        membership: MembershipId,
        now: OffsetDateTime,
    ) -> Result<Held, ActivityError> {
        let conn = self.conn()?;
        let membership = blob(membership.as_uuid());
        let leads = fetch_all(
            &conn,
            "SELECT id FROM activities WHERE leader_id = ?1 AND state <> 'cancelled'",
            [membership.clone()],
        )
        .await?;
        let sign_ups = fetch_all(
            &conn,
            "SELECT s.id FROM sign_ups s JOIN activities a ON a.id = s.activity_id
             WHERE s.participant_id = ?1 AND s.state = 'confirmed' AND a.starts_at > ?2",
            params![membership, to_text(now)?],
        )
        .await?;
        Ok(Held {
            leads: leads
                .iter()
                .map(|row| row.uuid(0).map(ActivityId::from_uuid))
                .collect::<Result<_, _>>()?,
            sign_ups: sign_ups
                .iter()
                .map(|row| row.uuid(0).map(SignUpId::from_uuid))
                .collect::<Result<_, _>>()?,
        })
    }
}

#[async_trait]
impl ActivityReadModel for ActivityLibsqlRepository {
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
        let mut values: Vec<Value> = vec![blob(member.organization.as_uuid()).into()];
        let drafts = if member.manages() {
            ""
        } else {
            "AND state <> 'draft'"
        };
        let in_state = if let Some(state) = state {
            values.push(state.as_str().into());
            "AND state = ?"
        } else {
            ""
        };
        let position_after = if let Some(after) = page.after() {
            values.push(match &after.key {
                SortKey::Time(at) => to_text(*at)?.into(),
                SortKey::Text(text) => text.clone().into(),
            });
            values.push(blob(after.id).into());
            format!("AND ({column}, id) {than} (?, ?)")
        } else {
            String::new()
        };
        values.push(page.fetch().into());
        let sql = format!(
            "{ACTIVITIES} WHERE organization_id = ? {drafts} {in_state} {position_after}
             ORDER BY {column} {direction}, id {direction} LIMIT ?"
        );
        let rows = fetch_all(&self.conn()?, &sql, values).await?;
        let activities = rows.iter().map(activity_view).collect::<Result<_, _>>()?;
        Ok(page.page(activities, position))
    }

    async fn activity(
        &self,
        member: &Member,
        id: ActivityId,
    ) -> Result<ActivityView, ActivityError> {
        let activity = Self::load(&self.conn()?, member, id).await?;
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
        let sql = format!("{ACTIVITIES} WHERE id IN ({})", placeholders(ids.len()));
        let ids: Vec<Value> = ids.iter().map(|id| blob(id.as_uuid()).into()).collect();
        let rows = fetch_all(&self.conn()?, &sql, ids).await?;
        rows.iter().map(activity_view).collect()
    }

    async fn sign_ups_of(
        &self,
        actor: &Actor,
        page: PageRequest,
    ) -> Result<Page<SignUpView>, ActivityError> {
        let after = page.after();
        let rows = fetch_all(
            &self.conn()?,
            &format!(
                "{SIGN_UPS} WHERE user_id = ?1 AND (created_at, id) < (?2, ?3)
                     AND EXISTS (SELECT 1 FROM memberships m WHERE m.id = participant_id)
                 ORDER BY created_at DESC, id DESC LIMIT ?4"
            ),
            params![
                blob(actor.id.as_uuid()),
                to_text(after.at)?,
                blob(after.id),
                page.fetch()
            ],
        )
        .await?;
        sign_up_page(page, &rows)
    }

    async fn sign_ups_for(
        &self,
        member: &Member,
        activity: ActivityId,
        page: PageRequest,
    ) -> Result<Page<SignUpView>, ActivityError> {
        let after = page.after();
        let rows = fetch_all(
            &self.conn()?,
            &format!(
                "{SIGN_UPS} WHERE activity_id = ?1 AND organization_id = ?2
                     AND (?3 OR user_id = ?4) AND (created_at, id) < (?5, ?6)
                 ORDER BY created_at DESC, id DESC LIMIT ?7"
            ),
            params![
                blob(activity.as_uuid()),
                blob(member.organization.as_uuid()),
                member.manages(),
                blob(member.user.as_uuid()),
                to_text(after.at)?,
                blob(after.id),
                page.fetch()
            ],
        )
        .await?;
        sign_up_page(page, &rows)
    }

    async fn sign_up(&self, member: &Member, id: SignUpId) -> Result<SignUpView, ActivityError> {
        let sign_up = Self::load_sign_up(&self.conn()?, member, id).await?;
        Ok(SignUpView::from(&sign_up))
    }
}
