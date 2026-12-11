//! The starter's composition root. In order:
//!
//!   config -> telemetry -> the units `SERVE` names (default both):
//!     event: database (runs migrations) + file storage -> outbox
//!            dispatchers. No application, no token keys: it never reads or
//!            writes the signing key file.
//!     http:  database, storage and mailer (health checks; a bad setting
//!            fails the start) -> token keys -> application (+ the
//!            bootstrap admin) -> router (the app; with `--kind site`, also
//!            the public site, each on its own host) -> serve
//!   -> graceful shutdown.
//!
//! Each unit asks `Service` for what it needs; `Service` builds every piece
//! once, on first use (`service.rs`).
mod adapter;
mod app;
mod config;
mod db;
mod event;
mod health;
mod http;
mod service;

use std::time::Duration;

use common::telemetry;
use tokio_util::sync::CancellationToken;

use crate::{config::Config, service::Service};

/// How long shutdown waits for event handlers to finish what they hold.
const DRAIN: Duration = Duration::from_secs(10);

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let config = Config::from_env().map_err(anyhow::Error::msg)?;
    let telemetry = telemetry::init(&config.telemetry).map_err(anyhow::Error::from_boxed)?;
    let serve = config.serve;
    let service = Service::new(config, Some(telemetry.clone()));

    // --- event: durable delivery from the outbox --------------------------------
    let cancel = CancellationToken::new();
    let dispatchers = if serve.event {
        Some(event::spawn(&service, cancel.clone()).await?)
    } else {
        None
    };

    // --- http: serve until a shutdown signal -------------------------------------
    if serve.http {
        http::serve(&service, shutdown_signal()).await?;
    } else {
        tracing::info!("SERVE has no http: delivering events only");
        shutdown_signal().await;
    }

    // --- Graceful shutdown: requests are done; drain handlers, close the pool --
    cancel.cancel();
    if let Some(dispatchers) = dispatchers
        && tokio::time::timeout(DRAIN, dispatchers.wait())
            .await
            .is_err()
    {
        tracing::warn!(
            "event handlers did not finish in time; undelivered events stay in the outbox"
        );
    }
    service.close().await;
    tracing::info!("shut down cleanly");
    telemetry.shutdown();
    Ok(())
}

async fn shutdown_signal() {
    use tokio::signal::unix::{SignalKind, signal};
    let mut term = signal(SignalKind::terminate()).expect("install SIGTERM handler");
    tokio::select! {
        _ = term.recv() => {}
        _ = tokio::signal::ctrl_c() => {}
    }
    tracing::info!("shutdown signal received; finishing in-flight requests");
}
