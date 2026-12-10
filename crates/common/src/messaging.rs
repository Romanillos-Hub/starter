//! Messaging: the envelope, the handler contract, retry, and a lossy
//! in-process bus on tokio channels. The durable path is the SQL outbox
//! (adapters/outbox.rs); both feed the same `EventHandler`s, so a handler
//! never knows which transport delivered its event.
use std::{collections::HashMap, sync::Arc, time::Duration};

use serde::de::DeserializeOwned;
use tokio::sync::mpsc;
use tokio_util::{sync::CancellationToken, task::TaskTracker};
use tracing::Instrument;
use uuid::Uuid;

pub type BoxError = Box<dyn std::error::Error + Send + Sync>;

tokio::task_local! {
    static CORRELATION_ID: String;
}

/// Correlation id of the request or event being processed, if any. HTTP
/// middleware and `deliver` set it; outbox writers read it. It is optional
/// observability metadata, which is why it may travel implicitly. Anything
/// the business logic needs (the actor!) is passed as an explicit argument.
pub fn current_correlation_id() -> Option<String> {
    CORRELATION_ID.try_with(Clone::clone).ok()
}

pub async fn with_correlation_id<F: Future>(id: String, fut: F) -> F::Output {
    CORRELATION_ID.scope(id, fut).await
}

/// A domain event as the outbox stores it: a stable wire name
/// (`<context>.<EventName>`, never renamed in production) and a JSON payload.
pub trait DomainEvent {
    fn name(&self) -> &'static str;
    fn payload(&self) -> serde_json::Value;
}

/// The envelopes for `events`, carrying the current correlation id.
pub fn to_envelopes<E: DomainEvent>(events: &[E]) -> Vec<Envelope> {
    let correlation_id = current_correlation_id();
    events
        .iter()
        .map(|e| Envelope::new(e.name(), e.payload(), correlation_id.clone()))
        .collect()
}

#[derive(Debug, Clone, PartialEq)]
pub struct Envelope {
    /// Unique per event. Handlers use it as their idempotency key.
    pub id: Uuid,
    /// Wire name, e.g. `booking.BookingConfirmed`.
    pub name: String,
    pub payload: serde_json::Value,
    /// Set where a request enters the system; copied to every event it causes.
    pub correlation_id: Option<String>,
    /// W3C trace context of the span that produced the event, so a trace
    /// continues into the handlers. `None` when tracing is not exported.
    pub traceparent: Option<String>,
}

impl Envelope {
    pub fn new(name: &str, payload: serde_json::Value, correlation_id: Option<String>) -> Self {
        Self {
            id: Uuid::now_v7(),
            name: name.to_owned(),
            payload,
            correlation_id,
            traceparent: obs::current_traceparent(),
        }
    }

    /// How long ago the event was created (its id is a `UUIDv7`, which embeds
    /// the creation time).
    pub fn age(&self) -> Option<std::time::Duration> {
        let (secs, nanos) = self.id.get_timestamp()?.to_unix();
        let created = std::time::UNIX_EPOCH + std::time::Duration::new(secs, nanos);
        std::time::SystemTime::now().duration_since(created).ok()
    }

    pub fn decode<T: DeserializeOwned>(&self) -> Result<T, HandlerError> {
        serde_json::from_value(self.payload.clone()).map_err(|e| HandlerError::Permanent(e.into()))
    }
}

#[derive(Debug, thiserror::Error)]
pub enum HandlerError {
    /// Worth retrying: timeouts, locked rows, a dependency that is down.
    #[error("transient: {0}")]
    Transient(#[source] BoxError),
    /// Retrying cannot help (malformed payload, violated invariant): dead-letter now.
    #[error("permanent: {0}")]
    Permanent(#[source] BoxError),
}

/// Delivery is at-least-once: `handle` WILL sometimes run twice for the same
/// envelope, so it must be idempotent.
#[async_trait::async_trait]
pub trait EventHandler: Send + Sync {
    /// Stable identity (it keys delivery tracking). Renaming it in production
    /// replays every event to the "new" handler.
    fn name(&self) -> &'static str;
    /// Wire names of the events this handler consumes.
    fn events(&self) -> &'static [&'static str];
    async fn handle(&self, envelope: &Envelope) -> Result<(), HandlerError>;
}

#[derive(Debug, Clone)]
pub struct RetryPolicy {
    pub max_attempts: u32,
    pub initial_backoff: Duration,
    pub max_backoff: Duration,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self {
            max_attempts: 5,
            initial_backoff: Duration::from_millis(200),
            max_backoff: Duration::from_secs(30),
        }
    }
}

/// Run one handler for one envelope with retries. `Err(reason)` means the
/// message is poison for this handler and must be dead-lettered.
pub async fn deliver(
    handler: &dyn EventHandler,
    envelope: &Envelope,
    policy: &RetryPolicy,
) -> Result<(), String> {
    let span = obs::event_span(
        handler.name(),
        &envelope.name,
        envelope.traceparent.as_deref(),
    );
    let started = std::time::Instant::now();
    let result = attempt(handler, envelope, policy).instrument(span).await;
    let outcome = if result.is_ok() { "done" } else { "dead" };
    obs::record_event_handled(handler.name(), outcome, started.elapsed(), envelope.age());
    result
}

async fn attempt(
    handler: &dyn EventHandler,
    envelope: &Envelope,
    policy: &RetryPolicy,
) -> Result<(), String> {
    let mut backoff = policy.initial_backoff;
    for attempt in 1..=policy.max_attempts {
        let outcome = match &envelope.correlation_id {
            Some(id) => with_correlation_id(id.clone(), handler.handle(envelope)).await,
            None => handler.handle(envelope).await,
        };
        match outcome {
            Ok(()) => return Ok(()),
            Err(HandlerError::Permanent(e)) => return Err(e.to_string()),
            Err(HandlerError::Transient(e)) if attempt == policy.max_attempts => {
                return Err(format!("gave up after {attempt} attempts: {e}"));
            }
            Err(HandlerError::Transient(e)) => {
                obs::record_event_retry(handler.name());
                tracing::warn!(
                    handler = handler.name(), event = %envelope.name, event_id = %envelope.id,
                    correlation_id = ?envelope.correlation_id, attempt, error = %e,
                    "event handler failed; retrying"
                );
                tokio::time::sleep(backoff).await;
                backoff = (backoff * 2).min(policy.max_backoff);
            }
        }
    }
    Err("retry policy allows zero attempts".into())
}

/// In-process pub/sub: the Go-channel equivalent. One bounded queue and one
/// worker task per handler, so a slow handler applies backpressure to
/// publishers instead of dropping events, and never blocks other handlers.
///
/// It is NOT durable: events queued at crash time are gone. Use it for tests
/// and for events you can afford to lose (cache busting, live UI pushes).
pub struct InMemoryBus {
    routes: HashMap<&'static str, Vec<mpsc::Sender<Envelope>>>,
    tracker: TaskTracker,
    cancel: CancellationToken,
}

impl InMemoryBus {
    pub fn new(handlers: Vec<Arc<dyn EventHandler>>, policy: RetryPolicy, buffer: usize) -> Self {
        let tracker = TaskTracker::new();
        let cancel = CancellationToken::new();
        let mut routes: HashMap<&'static str, Vec<mpsc::Sender<Envelope>>> = HashMap::new();

        for handler in handlers {
            let (tx, mut rx) = mpsc::channel::<Envelope>(buffer);
            for event in handler.events() {
                routes.entry(event).or_default().push(tx.clone());
            }
            let (policy, cancel) = (policy.clone(), cancel.clone());
            tracker.spawn(async move {
                loop {
                    let envelope = tokio::select! {
                        biased;
                        m = rx.recv() => match m { Some(m) => m, None => break },
                        () = cancel.cancelled() => break,
                    };
                    if let Err(reason) = deliver(handler.as_ref(), &envelope, &policy).await {
                        tracing::error!(
                            handler = handler.name(), event = %envelope.name,
                            event_id = %envelope.id, %reason, "event dropped (in-memory bus)"
                        );
                    }
                }
            });
        }
        tracker.close();
        Self {
            routes,
            tracker,
            cancel,
        }
    }

    /// Waits for queue space; an event nobody subscribes to is discarded.
    pub async fn publish(&self, envelope: Envelope) {
        if let Some(queues) = self.routes.get(envelope.name.as_str()) {
            for queue in queues {
                // Err only when the worker is gone, i.e. during shutdown.
                let _ = queue.send(envelope.clone()).await;
            }
        }
    }

    /// Drain what is queued, then stop. Call from graceful shutdown.
    pub async fn shutdown(mut self, grace: Duration) {
        self.routes.clear(); // drops senders: workers exit once queues are empty
        if tokio::time::timeout(grace, self.tracker.wait())
            .await
            .is_err()
        {
            self.cancel.cancel();
            self.tracker.wait().await;
        }
    }
}

/// Telemetry when the `telemetry` feature is on; nothing otherwise, so the
/// envelope and the handler contract stay usable from pure crates.
mod obs {
    #[cfg(feature = "telemetry")]
    pub use crate::telemetry::{
        current_traceparent, event_span, record_event_handled, record_event_retry,
    };

    #[cfg(not(feature = "telemetry"))]
    pub fn current_traceparent() -> Option<String> {
        None
    }

    #[cfg(not(feature = "telemetry"))]
    pub fn event_span(handler: &str, event: &str, _traceparent: Option<&str>) -> tracing::Span {
        tracing::info_span!("event.handle", handler, event)
    }

    #[cfg(not(feature = "telemetry"))]
    pub fn record_event_handled(
        _handler: &'static str,
        _outcome: &'static str,
        _took: std::time::Duration,
        _lag: Option<std::time::Duration>,
    ) {
    }

    #[cfg(not(feature = "telemetry"))]
    pub fn record_event_retry(_handler: &'static str) {}
}
