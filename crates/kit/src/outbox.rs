//! Durable event delivery with no broker: the outbox table IS the queue.
//! Each handler independently works through the events it subscribes to and
//! records an `outbox_handled` row per event, so delivery survives restarts
//! and one failing handler never blocks or replays the others.
use std::{sync::Arc, time::Duration};

use sqlx::{PgPool, SqlitePool};
use tokio::sync::Notify;
use tokio_util::{sync::CancellationToken, task::TaskTracker};
use uuid::Uuid;

use crate::messaging::{Envelope, EventHandler, RetryPolicy, deliver};

#[async_trait::async_trait]
pub trait OutboxStore: Send + Sync {
    /// Oldest events named in `events` that `handler` has not finished yet.
    async fn pending(
        &self,
        handler: &str,
        events: &[&str],
        limit: i64,
    ) -> Result<Vec<Envelope>, sqlx::Error>;

    /// Record the outcome (`done` or `dead`). Idempotent.
    async fn mark(
        &self,
        event_id: Uuid,
        handler: &str,
        status: &str,
        error: Option<&str>,
    ) -> Result<(), sqlx::Error>;
}

/// Deliver everything currently pending for one handler, oldest first.
/// Returns how many events were processed.
pub async fn dispatch_pending(
    store: &dyn OutboxStore,
    handler: &dyn EventHandler,
    policy: &RetryPolicy,
) -> Result<usize, sqlx::Error> {
    let mut processed = 0;
    loop {
        let batch = store.pending(handler.name(), handler.events(), 50).await?;
        if batch.is_empty() {
            return Ok(processed);
        }
        for envelope in batch {
            match deliver(handler, &envelope, policy).await {
                Ok(()) => {
                    store
                        .mark(envelope.id, handler.name(), "done", None)
                        .await?;
                }
                Err(reason) => {
                    // Poison message: park it and move on so the handler is
                    // not stuck forever. This must page a human.
                    tracing::error!(
                        handler = handler.name(), event = %envelope.name,
                        event_id = %envelope.id, %reason, "event dead-lettered"
                    );
                    store
                        .mark(envelope.id, handler.name(), "dead", Some(&reason))
                        .await?;
                }
            }
            processed += 1;
        }
    }
}

/// One loop per handler: drain, then sleep until a commit pings `wake`, the
/// poll interval elapses (catches missed pings and other processes), or
/// shutdown. Await the returned tracker (after cancelling) to drain.
pub fn spawn_dispatchers(
    store: Arc<dyn OutboxStore>,
    handlers: Vec<Arc<dyn EventHandler>>,
    policy: RetryPolicy,
    wake: Arc<Notify>,
    poll: Duration,
    cancel: CancellationToken,
) -> TaskTracker {
    let tracker = TaskTracker::new();
    for handler in handlers {
        let (store, policy, wake, cancel) =
            (store.clone(), policy.clone(), wake.clone(), cancel.clone());
        tracker.spawn(async move {
            while !cancel.is_cancelled() {
                if let Err(e) = dispatch_pending(store.as_ref(), handler.as_ref(), &policy).await {
                    tracing::error!(handler = handler.name(), error = %e, "outbox dispatch failed");
                }
                tokio::select! {
                    () = wake.notified() => {}
                    () = tokio::time::sleep(poll) => {}
                    () = cancel.cancelled() => {}
                }
            }
        });
    }
    tracker.close();
    tracker
}

pub struct SqliteOutbox(pub SqlitePool);

#[async_trait::async_trait]
impl OutboxStore for SqliteOutbox {
    async fn pending(
        &self,
        handler: &str,
        events: &[&str],
        limit: i64,
    ) -> Result<Vec<Envelope>, sqlx::Error> {
        let names = serde_json::to_string(events).expect("event names serialize");
        let rows: Vec<(Uuid, String, String, Option<String>, Option<String>)> = sqlx::query_as(
            "SELECT o.id, o.name, o.payload, o.correlation_id, o.traceparent
               FROM outbox o
              WHERE o.name IN (SELECT value FROM json_each(?1))
                AND NOT EXISTS (SELECT 1 FROM outbox_handled h
                                 WHERE h.event_id = o.id AND h.handler = ?2)
              ORDER BY o.seq
              LIMIT ?3",
        )
        .bind(names)
        .bind(handler)
        .bind(limit)
        .fetch_all(&self.0)
        .await?;
        rows.into_iter()
            .map(|(id, name, payload, correlation_id, traceparent)| {
                let payload =
                    serde_json::from_str(&payload).map_err(|e| sqlx::Error::Decode(e.into()))?;
                Ok(Envelope {
                    id,
                    name,
                    payload,
                    correlation_id,
                    traceparent,
                })
            })
            .collect()
    }

    async fn mark(
        &self,
        event_id: Uuid,
        handler: &str,
        status: &str,
        error: Option<&str>,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(
            "INSERT INTO outbox_handled (event_id, handler, status, error) VALUES (?, ?, ?, ?)
             ON CONFLICT (event_id, handler) DO NOTHING",
        )
        .bind(event_id)
        .bind(handler)
        .bind(status)
        .bind(error)
        .execute(&self.0)
        .await?;
        Ok(())
    }
}

pub struct PgOutbox(pub PgPool);

#[async_trait::async_trait]
impl OutboxStore for PgOutbox {
    async fn pending(
        &self,
        handler: &str,
        events: &[&str],
        limit: i64,
    ) -> Result<Vec<Envelope>, sqlx::Error> {
        let names: Vec<String> = events.iter().map(|s| (*s).to_owned()).collect();
        let rows: Vec<(
            Uuid,
            String,
            serde_json::Value,
            Option<String>,
            Option<String>,
        )> = sqlx::query_as(
            "SELECT o.id, o.name, o.payload, o.correlation_id, o.traceparent
               FROM outbox o
              WHERE o.name = ANY($1)
                AND NOT EXISTS (SELECT 1 FROM outbox_handled h
                                 WHERE h.event_id = o.id AND h.handler = $2)
              ORDER BY o.seq
              LIMIT $3",
        )
        .bind(names)
        .bind(handler)
        .bind(limit)
        .fetch_all(&self.0)
        .await?;
        Ok(rows
            .into_iter()
            .map(
                |(id, name, payload, correlation_id, traceparent)| Envelope {
                    id,
                    name,
                    payload,
                    correlation_id,
                    traceparent,
                },
            )
            .collect())
    }

    async fn mark(
        &self,
        event_id: Uuid,
        handler: &str,
        status: &str,
        error: Option<&str>,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(
            "INSERT INTO outbox_handled (event_id, handler, status, error) VALUES ($1, $2, $3, $4)
             ON CONFLICT (event_id, handler) DO NOTHING",
        )
        .bind(event_id)
        .bind(handler)
        .bind(status)
        .bind(error)
        .execute(&self.0)
        .await?;
        Ok(())
    }
}
