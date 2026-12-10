//! The `event` unit: the outbox dispatchers, one per handler, delivering
//! durably from the outbox table.
use std::{sync::Arc, time::Duration};

use common::{
    messaging::{EventHandler, RetryPolicy},
    outbox,
};
use port::event::{LogNoteActivity, RemoveUnusedContent};
use tokio_util::{sync::CancellationToken, task::TaskTracker};

use crate::service::Service;

/// How often a dispatcher looks at the outbox when nothing woke it.
const POLL: Duration = Duration::from_secs(5);

/// Every event handler. Register a new one here.
fn handlers(app: &Arc<app::Application>) -> Vec<Arc<dyn EventHandler>> {
    vec![
        Arc::new(LogNoteActivity),
        Arc::new(RemoveUnusedContent::new(app.clone())),
    ]
}

/// Start the dispatchers; they stop when `cancel` fires.
pub async fn spawn(service: &Service, cancel: CancellationToken) -> anyhow::Result<TaskTracker> {
    let adapters = service.adapters().await?;
    let app = service.app().await?;
    Ok(outbox::spawn_dispatchers(
        adapters.outbox.clone(),
        handlers(app),
        RetryPolicy::default(),
        service.wake(),
        POLL,
        cancel,
    ))
}
