//! The handler decorator: every command and query runs inside a span named
//! `<kind>.<name>` and records its duration and outcome, so a new use case
//! is observable without writing any telemetry code.
//!
//! ```ignore
//! decorate("command", "write_note", async { ... }).await
//! ```
//! The metric goes through the `OpenTelemetry` global meter: a no-op until
//! `common::telemetry::init` installs a provider.
use std::{sync::OnceLock, time::Instant};

use opentelemetry::{
    KeyValue,
    metrics::{Counter, Histogram},
};
use tracing::Instrument;

struct Instruments {
    duration: Histogram<f64>,
    errors: Counter<u64>,
}

fn instruments() -> &'static Instruments {
    static INSTRUMENTS: OnceLock<Instruments> = OnceLock::new();
    INSTRUMENTS.get_or_init(|| {
        let meter = opentelemetry::global::meter("app");
        Instruments {
            duration: meter
                .f64_histogram("app_handler_duration_seconds")
                .with_description("Time spent in a command or query handler")
                .build(),
            errors: meter
                .u64_counter("app_handler_errors_total")
                .with_description("Commands and queries that returned an error")
                .build(),
        }
    })
}

/// Run `fut` as the handler `kind`.`name` (`kind`: `command` or `query`).
pub async fn decorate<T, E, F>(kind: &'static str, name: &'static str, fut: F) -> Result<T, E>
where
    F: Future<Output = Result<T, E>>,
    E: std::fmt::Display,
{
    let span = tracing::info_span!("handler", otel.name = %format!("{kind}.{name}"), kind, name);
    let started = Instant::now();
    let result = fut.instrument(span.clone()).await;
    let outcome = if result.is_ok() { "ok" } else { "error" };
    let attributes = [
        KeyValue::new("kind", kind),
        KeyValue::new("handler", name),
        KeyValue::new("outcome", outcome),
    ];
    instruments()
        .duration
        .record(started.elapsed().as_secs_f64(), &attributes);
    if let Err(e) = &result {
        instruments().errors.add(1, &attributes[..2]);
        span.in_scope(|| tracing::debug!(error = %e, "handler failed"));
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn the_result_passes_through() {
        let ok: Result<u8, String> = decorate("query", "answer", async { Ok(42) }).await;
        assert_eq!(ok, Ok(42));
        let err: Result<u8, String> = decorate("command", "fail", async { Err("no".into()) }).await;
        assert_eq!(err, Err("no".to_owned()));
    }
}
