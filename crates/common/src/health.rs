//! Health endpoints (hub common).
//!
//!   GET /healthz  liveness: the process is up and serving. Checks nothing
//!                 else, on purpose: a container orchestrator restarts a
//!                 service whose liveness probe fails, and restarting does
//!                 not fix a database that is down.
//!   GET /health   status of the server and of every connection it depends
//!                 on (database, file storage, mail server...), as JSON.
//!                 200 when it can serve, 503 when a critical dependency is
//!                 failing. Use it for readiness probes, uptime monitors and
//!                 humans.
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

#[cfg(feature = "http")]
use axum::{Json, Router, extract::State, http::StatusCode, routing::get};
use serde::Serialize;

pub type BoxError = Box<dyn std::error::Error + Send + Sync>;

/// One dependency. Implementations must be cheap (a `SELECT 1`, not a scan).
#[async_trait::async_trait]
pub trait HealthCheck: Send + Sync {
    /// Key in the report: `database`, `storage`, `email`...
    fn name(&self) -> &'static str;
    /// `true`: the service cannot do its job without this (overall status
    /// `down`, HTTP 503). `false`: it keeps working with reduced function
    /// (overall `degraded`, HTTP 200).
    fn critical(&self) -> bool;
    async fn check(&self) -> Result<(), BoxError>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Ok,
    Degraded,
    Down,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CheckReport {
    /// `ok` or `down`.
    pub status: Status,
    pub critical: bool,
    pub latency_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Report {
    pub status: Status,
    pub service: String,
    pub version: String,
    pub uptime_seconds: u64,
    pub checks: BTreeMap<&'static str, CheckReport>,
}

pub struct Health {
    service: String,
    version: String,
    started: Instant,
    checks: Vec<Arc<dyn HealthCheck>>,
    /// Longest a single check may take before it counts as failing.
    timeout: Duration,
    /// `/health` is public and not rate limited, so results are reused for a
    /// few seconds: hammering it cannot hammer the database.
    cache_for: Duration,
    cached: Mutex<Option<(Instant, Report)>>,
}

impl Health {
    /// `version`: pass `env!("CARGO_PKG_VERSION")`.
    pub fn new(service: &str, version: &str, checks: Vec<Arc<dyn HealthCheck>>) -> Self {
        Self {
            service: service.to_owned(),
            version: version.to_owned(),
            started: Instant::now(),
            checks,
            timeout: Duration::from_secs(2),
            cache_for: Duration::from_secs(5),
            cached: Mutex::default(),
        }
    }

    #[must_use]
    pub fn with_timing(mut self, timeout: Duration, cache_for: Duration) -> Self {
        (self.timeout, self.cache_for) = (timeout, cache_for);
        self
    }

    pub async fn report(&self) -> Report {
        if let Some((at, report)) = self.cached.lock().unwrap().as_ref()
            && at.elapsed() < self.cache_for
        {
            return report.clone();
        }
        // All checks run at once, each under its own timeout.
        let mut running = tokio::task::JoinSet::new();
        for check in &self.checks {
            let (check, timeout) = (check.clone(), self.timeout);
            running.spawn(async move {
                let started = Instant::now();
                let outcome = match tokio::time::timeout(timeout, check.check()).await {
                    Ok(result) => result,
                    Err(_) => Err("timed out".into()),
                };
                if let Err(error) = &outcome {
                    // The reason goes to the log, never into the response:
                    // error text can contain hosts, users and paths.
                    tracing::warn!(check = check.name(), %error, "health check failing");
                }
                let latency_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
                let status = if outcome.is_ok() {
                    Status::Ok
                } else {
                    Status::Down
                };
                (
                    check.name(),
                    CheckReport {
                        status,
                        critical: check.critical(),
                        latency_ms,
                    },
                )
            });
        }
        let checks: BTreeMap<_, _> = running.join_all().await.into_iter().collect();

        let failing = |critical| {
            checks
                .values()
                .any(|c| c.status == Status::Down && c.critical == critical)
        };
        let status = if failing(true) {
            Status::Down
        } else if failing(false) {
            Status::Degraded
        } else {
            Status::Ok
        };
        let report = Report {
            status,
            service: self.service.clone(),
            version: self.version.clone(),
            uptime_seconds: self.started.elapsed().as_secs(),
            checks,
        };
        *self.cached.lock().unwrap() = Some((Instant::now(), report.clone()));
        report
    }
}

#[cfg(feature = "http")]
pub fn router(health: Arc<Health>) -> Router {
    Router::new()
        .route("/healthz", get(|| async { StatusCode::NO_CONTENT }))
        .route("/health", get(serve))
        .with_state(health)
}

#[cfg(feature = "http")]
async fn serve(State(health): State<Arc<Health>>) -> (StatusCode, Json<Report>) {
    let report = health.report().await;
    let code = if report.status == Status::Down {
        StatusCode::SERVICE_UNAVAILABLE
    } else {
        StatusCode::OK
    };
    (code, Json(report))
}
