//! Durable event delivery with no broker: the outbox table IS the queue.
//! Each handler independently works through the events it subscribes to and
//! records an `outbox_handled` row per event, so delivery survives restarts
//! and one failing handler never blocks or replays the others.
use std::{sync::Arc, time::Duration};

use tokio::sync::Notify;
use tokio_util::{sync::CancellationToken, task::TaskTracker};
use uuid::Uuid;

use crate::messaging::{BoxError, Envelope, EventHandler, RetryPolicy, deliver};

// One file per backend (`outbox/outbox_<backend>_store.rs`); prune.sh deletes the
// ones a project does not keep.
// db:sqlite:begin
mod outbox_sqlite_store;
pub use outbox_sqlite_store::OutboxSqliteStore;
// db:sqlite:end
// db:postgres:begin
mod outbox_postgres_store;
pub use outbox_postgres_store::OutboxPostgresStore;
// db:postgres:end
// db:libsql:begin
mod outbox_libsql_store;
pub use outbox_libsql_store::OutboxLibsqlStore;
// db:libsql:end

#[async_trait::async_trait]
pub trait OutboxStore: Send + Sync {
    /// Oldest events named in `events` that `handler` has not finished yet.
    async fn pending(
        &self,
        handler: &str,
        events: &[&str],
        limit: i64,
    ) -> Result<Vec<Envelope>, BoxError>;

    /// Record the outcome (`done` or `dead`). Idempotent.
    async fn mark(
        &self,
        event_id: Uuid,
        handler: &str,
        status: &str,
        error: Option<&str>,
    ) -> Result<(), BoxError>;
}

/// Deliver everything currently pending for one handler, oldest first.
/// Returns how many events were processed.
pub async fn dispatch_pending(
    store: &dyn OutboxStore,
    handler: &dyn EventHandler,
    policy: &RetryPolicy,
) -> Result<usize, BoxError> {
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
