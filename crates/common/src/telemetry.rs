//! Observability (hub common): logs, metrics and traces from one setup call.
//!
//!   logs     always on, to stdout (`LOG_LEVEL`, `LOG_FORMAT`)
//!   metrics  always collected and served at `GET /metrics` in the
//!            Prometheus text format
//!   OTLP     OFF by default. When `OTEL_EXPORTER_OTLP_ENDPOINT` is set,
//!            traces and the same metrics are also pushed there. OTLP is the
//!            protocol every observability backend accepts, so no vendor is
//!            named anywhere in the code.
//!
//! Spans come from `#[tracing::instrument]` on commands and queries plus one
//! span per HTTP request and per handled event; nothing else needs to be
//! instrumented by hand.
use std::{
    sync::{Arc, OnceLock},
    time::{Duration, Instant},
};

use axum::{
    Router,
    extract::{MatchedPath, Request, State},
    http::{HeaderMap, Method, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::get,
};
use opentelemetry::{
    Context, KeyValue,
    metrics::{Counter, Histogram, MeterProvider as _},
    propagation::{Extractor, Injector, TextMapPropagator},
    trace::TracerProvider as _,
};
use opentelemetry_otlp::WithExportConfig;
use opentelemetry_sdk::{
    Resource,
    metrics::{PeriodicReader, SdkMeterProvider},
    propagation::TraceContextPropagator,
    trace::SdkTracerProvider,
};
use tracing::Instrument;
use tracing_opentelemetry::OpenTelemetrySpanExt;
use tracing_subscriber::{EnvFilter, Layer, layer::SubscriberExt, util::SubscriberInitExt};

pub type BoxError = Box<dyn std::error::Error + Send + Sync>;

#[derive(Debug, Clone)]
pub struct TelemetryConfig {
    /// `OTEL_SERVICE_NAME`; defaults to the service's own name.
    pub service_name: String,
    /// `OTEL_EXPORTER_OTLP_ENDPOINT`, e.g. `http://localhost:4318`
    /// (OTLP over HTTP). `None` = nothing is exported.
    pub otlp_endpoint: Option<String>,
    /// `LOG_LEVEL`: a level or a `tracing` filter string. Default `info`.
    pub log_filter: String,
    /// `LOG_FORMAT`: `pretty` or `json`. Default: pretty on a terminal, JSON
    /// otherwise (containers, pipes).
    pub log_json: bool,
}

impl TelemetryConfig {
    /// Pass `|name| std::env::var(name).ok()` in `main`.
    pub fn from_lookup(
        default_service_name: &str,
        lookup: impl Fn(&str) -> Option<String>,
    ) -> Self {
        let get = |name: &str| {
            lookup(name)
                .map(|v| v.trim().to_owned())
                .filter(|v| !v.is_empty())
        };
        Self {
            service_name: get("OTEL_SERVICE_NAME")
                .unwrap_or_else(|| default_service_name.to_owned()),
            otlp_endpoint: get("OTEL_EXPORTER_OTLP_ENDPOINT"),
            log_filter: get("LOG_LEVEL").unwrap_or_else(|| "info".to_owned()),
            log_json: match get("LOG_FORMAT") {
                Some(format) => format.eq_ignore_ascii_case("json"),
                None => !std::io::IsTerminal::is_terminal(&std::io::stdout()),
            },
        }
    }
}

/// The upper bounds of the histograms' buckets, in seconds like what they
/// record. The library's own are meant for milliseconds: every request would
/// fall in the first one, and a percentile would mean nothing. A project's own
/// histogram in seconds needs `with_boundaries` too.
///
/// OpenTelemetry's for `http.server.request.duration`.
const REQUEST_SECONDS: [f64; 14] = [
    0.005, 0.01, 0.025, 0.05, 0.075, 0.1, 0.25, 0.5, 0.75, 1.0, 2.5, 5.0, 7.5, 10.0,
];
/// A handler may also send an email or call somebody else's API.
const HANDLER_SECONDS: [f64; 12] = [
    0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1.0, 2.5, 10.0, 30.0, 60.0,
];
/// From an event handled at once to one that waited for days. 300 is where the
/// `EventLagHigh` alert starts (hub-devops): it needs a bound of its own.
const LAG_SECONDS: [f64; 12] = [
    0.05, 0.1, 0.5, 1.0, 5.0, 15.0, 60.0, 300.0, 900.0, 3_600.0, 21_600.0, 86_400.0,
];

/// The instruments common records. Projects add their own business metrics
/// with `telemetry.meter()`; keep attribute values low-cardinality (a route
/// pattern or handler name, never an id or an email).
pub struct Metrics {
    http_duration: Histogram<f64>,
    event_duration: Histogram<f64>,
    event_lag: Histogram<f64>,
    event_retries: Counter<u64>,
    rate_limited: Counter<u64>,
}

static METRICS: OnceLock<Metrics> = OnceLock::new();

/// `None` until `init` has run (unit tests of other modules): recording is
/// then simply skipped.
fn metrics() -> Option<&'static Metrics> {
    METRICS.get()
}

pub struct Telemetry {
    registry: prometheus::Registry,
    meter_provider: SdkMeterProvider,
    tracer_provider: Option<SdkTracerProvider>,
}

/// Call once, first thing in `main`. Keep the returned value alive for the
/// life of the process and call `shutdown` on the way out so the last spans
/// and metrics are flushed.
pub fn init(config: &TelemetryConfig) -> Result<Arc<Telemetry>, BoxError> {
    let resource = Resource::builder()
        .with_service_name(config.service_name.clone())
        .build();

    // --- metrics: always to the Prometheus registry, optionally to OTLP ---
    let registry = prometheus::Registry::new();
    let prometheus_reader = opentelemetry_prometheus::exporter()
        .with_registry(registry.clone())
        .build()?;
    let mut meters = SdkMeterProvider::builder()
        .with_resource(resource.clone())
        .with_reader(prometheus_reader);
    if let Some(endpoint) = &config.otlp_endpoint {
        let exporter = opentelemetry_otlp::MetricExporter::builder()
            .with_http()
            .with_endpoint(signal_url(endpoint, "metrics"))
            .with_timeout(Duration::from_secs(5))
            .build()?;
        meters = meters.with_reader(PeriodicReader::builder(exporter).build());
    }
    let meter_provider = meters.build();
    let meter = meter_provider.meter("hub");
    let _ = METRICS.set(Metrics {
        http_duration: meter
            .f64_histogram("http.server.request.duration")
            .with_unit("s")
            .with_description("Duration of HTTP requests by method, route and status")
            .with_boundaries(REQUEST_SECONDS.to_vec())
            .build(),
        event_duration: meter
            .f64_histogram("hub.event.handle.duration")
            .with_unit("s")
            .with_description("Time one event handler took for one event, by handler and outcome")
            .with_boundaries(HANDLER_SECONDS.to_vec())
            .build(),
        event_lag: meter
            .f64_histogram("hub.event.lag")
            .with_unit("s")
            .with_description("Age of an event when its handler finished: the backlog signal")
            .with_boundaries(LAG_SECONDS.to_vec())
            .build(),
        event_retries: meter
            .u64_counter("hub.event.retries")
            .with_description("Handler attempts that failed and were retried")
            .build(),
        rate_limited: meter
            .u64_counter("hub.http.rate_limited")
            .with_description("Requests rejected with 429")
            .build(),
    });

    // --- traces: only when an OTLP endpoint is configured -----------------
    let tracer_provider = match &config.otlp_endpoint {
        None => None,
        Some(endpoint) => {
            let exporter = opentelemetry_otlp::SpanExporter::builder()
                .with_http()
                .with_endpoint(signal_url(endpoint, "traces"))
                .with_timeout(Duration::from_secs(5))
                .build()?;
            Some(
                SdkTracerProvider::builder()
                    .with_resource(resource)
                    .with_batch_exporter(exporter)
                    .build(),
            )
        }
    };

    // --- logs, and the bridge that turns `tracing` spans into OTel spans --
    let filter = EnvFilter::try_new(&config.log_filter)
        .map_err(|e| format!("LOG_LEVEL is not a valid filter: {e}"))?;
    let fmt = tracing_subscriber::fmt::layer();
    let fmt = if config.log_json {
        fmt.json().boxed()
    } else {
        fmt.boxed()
    };
    // Each output has its OWN filter. A single global one would mean that
    // quietening the logs (`LOG_LEVEL=warn`) silently switches tracing off,
    // because spans are created at `info`.
    let logs = fmt.with_filter(filter);
    let traces = tracer_provider.as_ref().map(|provider| {
        tracing_opentelemetry::layer()
            .with_tracer(provider.tracer("hub"))
            .with_filter(tracing_subscriber::filter::LevelFilter::INFO)
    });
    // `try_init`: a second call (tests) keeps the first subscriber.
    let _ = tracing_subscriber::registry()
        .with(logs)
        .with(traces)
        .try_init();

    if let Some(endpoint) = &config.otlp_endpoint {
        tracing::info!(%endpoint, service = %config.service_name, "OTLP export enabled");
    } else {
        tracing::info!("OTLP export is off (OTEL_EXPORTER_OTLP_ENDPOINT is not set)");
    }
    Ok(Arc::new(Telemetry {
        registry,
        meter_provider,
        tracer_provider,
    }))
}

/// OTLP/HTTP has one path per signal under the base endpoint.
fn signal_url(endpoint: &str, signal: &str) -> String {
    format!("{}/v1/{signal}", endpoint.trim_end_matches('/'))
}

impl Telemetry {
    /// For a project's own business metrics.
    pub fn meter(&self) -> opentelemetry::metrics::Meter {
        self.meter_provider.meter("app")
    }

    /// Everything collected so far, in the Prometheus text format.
    pub fn render_metrics(&self) -> String {
        let mut out = String::new();
        if let Err(e) =
            prometheus::TextEncoder::new().encode_utf8(&self.registry.gather(), &mut out)
        {
            tracing::error!(error = %e, "could not render metrics");
        }
        out
    }

    /// Report the connection pool as gauges, read at collection time.
    pub fn observe_pool(
        &self,
        size: impl Fn() -> u32 + Send + Sync + 'static,
        idle: impl Fn() -> usize + Send + Sync + 'static,
    ) {
        let meter = self.meter_provider.meter("hub");
        let _ = meter
            .u64_observable_gauge("hub.db.pool.connections")
            .with_description("Open database connections, by state")
            .with_callback(move |observer| {
                let (total, idle) = (u64::from(size()), idle() as u64);
                observer.observe(idle, &[KeyValue::new("state", "idle")]);
                observer.observe(
                    total.saturating_sub(idle),
                    &[KeyValue::new("state", "used")],
                );
            })
            .build();
    }

    /// Flush and stop exporters. Blocking; call it last in `main`.
    pub fn shutdown(&self) {
        if let Some(traces) = &self.tracer_provider {
            let _ = traces.shutdown();
        }
        let _ = self.meter_provider.shutdown();
    }

    /// Push what is buffered now (used by tests; `shutdown` also flushes).
    pub fn flush(&self) {
        if let Some(traces) = &self.tracer_provider {
            let _ = traces.force_flush();
        }
        let _ = self.meter_provider.force_flush();
    }
}

// --- HTTP -----------------------------------------------------------------

/// `GET /metrics`. On by default. Metrics describe the service's internals,
/// so do not leave the endpoint open to the internet: either keep it off the
/// public route at the reverse proxy, or set `METRICS_TOKEN`, after which
/// scrapers must send `Authorization: Bearer <token>`.
pub fn metrics_router(telemetry: Arc<Telemetry>, token: Option<String>) -> Router {
    let token = token.map(|t| t.trim().to_owned()).filter(|t| !t.is_empty());
    Router::new()
        .route("/metrics", get(serve_metrics))
        .with_state((telemetry, token.map(Arc::new)))
}

async fn serve_metrics(
    State((telemetry, token)): State<(Arc<Telemetry>, Option<Arc<String>>)>,
    headers: HeaderMap,
) -> Response {
    if let Some(expected) = token {
        let given = headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok());
        let given = given
            .and_then(|v| v.strip_prefix("Bearer "))
            .unwrap_or_default();
        if !constant_time_eq(given.as_bytes(), expected.as_bytes()) {
            return StatusCode::UNAUTHORIZED.into_response();
        }
    }
    (
        [(header::CONTENT_TYPE, "text/plain; version=0.0.4")],
        telemetry.render_metrics(),
    )
        .into_response()
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// Wrap a router so every request gets a span and a duration measurement.
/// Apply it LAST, to the fully merged router: the time then includes every
/// other middleware, and unmatched (404) requests are recorded too. Merging
/// more routers after layering replaces the layered fallback.
///
/// Behind a switch that picks a router itself (one router per host, any
/// fallback), the route is only known once the inner router has matched:
/// give each inner router [`route_layer`] so the span and the metrics still
/// name it.
pub fn http_layer<S: Clone + Send + Sync + 'static>(router: Router<S>) -> Router<S> {
    router.layer(middleware::from_fn(track_http))
}

/// Report the matched route to [`http_layer`] from inside a router that the
/// outer one reaches through a fallback (see there). Harmless when the
/// outer router already knows the route.
pub fn route_layer<S: Clone + Send + Sync + 'static>(router: Router<S>) -> Router<S> {
    router.layer(middleware::from_fn(record_route))
}

/// The route pattern an inner router matched, carried out on the response.
#[derive(Clone)]
struct MatchedRoute(String);

async fn record_route(request: Request, next: Next) -> Response {
    let route = request
        .extensions()
        .get::<MatchedPath>()
        .map(|p| p.as_str().to_owned());
    if let Some(route) = &route {
        // The request's span is the current one here: log lines written while
        // the handler runs carry the route.
        tracing::Span::current().record("http.route", route.as_str());
    }
    let mut response = next.run(request).await;
    if let Some(route) = route {
        response.extensions_mut().insert(MatchedRoute(route));
    }
    response
}

/// The method as a label. Whoever sends a request may invent one, and each
/// would be a time series forever: what is not a known method is `_OTHER`, as
/// OpenTelemetry names it.
fn method_label(method: &Method) -> &'static str {
    const KNOWN: [&str; 9] = [
        "GET", "HEAD", "POST", "PUT", "PATCH", "DELETE", "OPTIONS", "TRACE", "CONNECT",
    ];
    let known = KNOWN.into_iter().find(|known| *known == method.as_str());
    known.unwrap_or("_OTHER")
}

async fn track_http(request: Request, next: Next) -> Response {
    let started = Instant::now();
    let method = method_label(request.method());
    // The route PATTERN (`/bookings/{id}/confirm`), never the raw path:
    // ids in metric labels would create one time series per booking.
    let known = request
        .extensions()
        .get::<MatchedPath>()
        .map(|p| p.as_str().to_owned());

    let span = tracing::info_span!(
        "http.request",
        otel.name = tracing::field::Empty,
        otel.kind = "server",
        http.request.method = method,
        http.route = tracing::field::Empty,
        http.response.status_code = tracing::field::Empty,
    );
    if let Some(route) = &known {
        span.record("http.route", route.as_str());
    }
    // Continue the caller's trace if it sent a W3C `traceparent` header.
    let _ = span.set_parent(extract_context(&HeaderCarrier(request.headers())));

    let response = next.run(request).instrument(span.clone()).await;

    let route = known
        .or_else(|| {
            response
                .extensions()
                .get::<MatchedRoute>()
                .map(|r| r.0.clone())
        })
        .unwrap_or_else(|| "unmatched".to_owned());
    let status = response.status().as_u16();
    span.record("http.route", route.as_str());
    span.record("otel.name", format!("{method} {route}"));
    span.record("http.response.status_code", status);
    if let Some(m) = metrics() {
        if status == 429 {
            m.rate_limited
                .add(1, &[KeyValue::new("http.route", route.clone())]);
        }
        m.http_duration.record(
            started.elapsed().as_secs_f64(),
            &[
                KeyValue::new("http.request.method", method),
                KeyValue::new("http.route", route),
                KeyValue::new("http.response.status_code", i64::from(status)),
            ],
        );
    }
    response
}

// --- trace context across the outbox -------------------------------------

/// The current span's W3C `traceparent`, to store on an outbox event so the
/// trace continues in whichever handler processes it later. `None` when
/// tracing is not being exported.
pub fn current_traceparent() -> Option<String> {
    let mut carrier = StringCarrier(None);
    TraceContextPropagator::new().inject_context(&tracing::Span::current().context(), &mut carrier);
    carrier.0
}

/// A span for handling one event, attached to the trace that produced it.
pub fn event_span(handler: &str, event: &str, traceparent: Option<&str>) -> tracing::Span {
    let span = tracing::info_span!(
        "event.handle",
        otel.name = %format!("{handler} {event}"),
        otel.kind = "consumer",
        handler,
        event,
    );
    if let Some(parent) = traceparent {
        let _ = span.set_parent(extract_context(&StringCarrier(Some(parent.to_owned()))));
    }
    span
}

/// Recorded by the messaging module once per (event, handler).
pub fn record_event_handled(
    handler: &'static str,
    outcome: &'static str,
    took: Duration,
    lag: Option<Duration>,
) {
    let Some(m) = metrics() else { return };
    let attributes = [
        KeyValue::new("handler", handler),
        KeyValue::new("outcome", outcome),
    ];
    m.event_duration.record(took.as_secs_f64(), &attributes);
    if let Some(lag) = lag {
        m.event_lag.record(lag.as_secs_f64(), &attributes);
    }
}

pub fn record_event_retry(handler: &'static str) {
    if let Some(m) = metrics() {
        m.event_retries.add(1, &[KeyValue::new("handler", handler)]);
    }
}

fn extract_context(carrier: &dyn Extractor) -> Context {
    TraceContextPropagator::new().extract(carrier)
}

struct HeaderCarrier<'a>(&'a HeaderMap);

impl Extractor for HeaderCarrier<'_> {
    fn get(&self, key: &str) -> Option<&str> {
        self.0.get(key)?.to_str().ok()
    }
    fn keys(&self) -> Vec<&str> {
        self.0.keys().map(axum::http::HeaderName::as_str).collect()
    }
}

/// Carries just the `traceparent` value.
struct StringCarrier(Option<String>);

impl Injector for StringCarrier {
    fn set(&mut self, key: &str, value: String) {
        if key == "traceparent" {
            self.0 = Some(value);
        }
    }
}

impl Extractor for StringCarrier {
    fn get(&self, key: &str) -> Option<&str> {
        if key == "traceparent" {
            self.0.as_deref()
        } else {
            None
        }
    }
    fn keys(&self) -> Vec<&str> {
        vec!["traceparent"]
    }
}

#[cfg(test)]
mod tests {
    use axum::body::Body;
    use tower::ServiceExt as _;

    use super::*;

    /// What the host switch does: route the request with a router of its own.
    fn behind_a_switch(inner: Router) -> Router {
        Router::new()
            .fallback(move |request: Request| async move { inner.oneshot(request).await.unwrap() })
    }

    async fn route_of(router: Router, uri: &str) -> Option<String> {
        let response = router
            .oneshot(Request::get(uri).body(Body::empty()).unwrap())
            .await
            .unwrap();
        response
            .extensions()
            .get::<MatchedRoute>()
            .map(|r| r.0.clone())
    }

    #[tokio::test]
    async fn a_router_behind_a_switch_names_its_route() {
        let api = Router::new().route("/notes/{id}", get(|| async { "note" }));
        let inner = route_layer(Router::new().nest("/api", api));
        assert_eq!(
            route_of(behind_a_switch(inner.clone()), "/api/notes/1").await,
            Some("/api/notes/{id}".to_owned())
        );
        assert_eq!(route_of(behind_a_switch(inner), "/nothing").await, None);
    }

    #[tokio::test]
    async fn the_metrics_have_buckets_in_seconds_and_no_invented_method() {
        let config = TelemetryConfig::from_lookup("test", |_| None);
        let telemetry = init(&config).unwrap();
        let router = http_layer(Router::new().route("/measured", get(|| async { "" })));
        for method in ["GET", "BREW", "get", "X-1", "X-2"] {
            let request = Request::builder().method(method).uri("/measured");
            let request = request.body(Body::empty()).unwrap();
            router.clone().oneshot(request).await.unwrap();
        }
        let third = Duration::from_millis(300);
        record_event_handled("measured", "done", third, Some(third));

        let metrics = telemetry.render_metrics();
        let lines = |name: &str| {
            let of = metrics.lines().filter(|line| line.starts_with(name));
            of.filter(|line| line.contains("measured"))
                .collect::<Vec<_>>()
        };
        let bounds = |name: &str| {
            let of = lines(&format!("{name}_bucket"));
            let bound = |line: &str| {
                let from = line.split_once("le=\"").unwrap().1;
                from.split_once('"').unwrap().0.parse::<f64>().unwrap()
            };
            let mut all: Vec<f64> = of.into_iter().map(bound).collect();
            all.sort_by(f64::total_cmp);
            all.dedup();
            assert_eq!(all.pop(), Some(f64::INFINITY));
            all
        };
        assert_eq!(
            bounds("http_server_request_duration_seconds"),
            REQUEST_SECONDS
        );
        assert_eq!(bounds("hub_event_handle_duration_seconds"), HANDLER_SECONDS);
        assert_eq!(bounds("hub_event_lag_seconds"), LAG_SECONDS);

        let counts = lines("http_server_request_duration_seconds_count");
        let of = |method: &str| {
            let label = format!("http_request_method=\"{method}\"");
            let mut found = counts.iter().filter(|line| line.contains(&label));
            found.next().map(|line| line.rsplit_once(' ').unwrap().1)
        };
        assert_eq!(counts.len(), 2, "{counts:#?}");
        assert_eq!((of("GET"), of("_OTHER")), (Some("1"), Some("4")));
    }
}
