//! The `event` unit: the outbox dispatchers, one per handler, delivering
//! durably from the outbox table. It builds only what its handlers use
//! (the database and storage), never the `Application` or the token keys.
use std::{sync::Arc, time::Duration};

use app::{
    command::{ReleaseMemberHandler, RemoveBlobHandler},
    storage::FileStorage,
};
use common::{
    clock::SystemClock,
    messaging::{EventHandler, RetryPolicy},
    outbox,
};
use port::event::{LogNoteActivity, ReleaseFormerMember, RemoveUnusedContent};
use tokio_util::{sync::CancellationToken, task::TaskTracker};

use crate::{adapter::Adapters, service::Service};

/// How often a dispatcher looks at the outbox when nothing woke it.
const POLL: Duration = Duration::from_secs(5);

/// Every event handler. Register a new one here, giving it just the ports
/// it uses.
fn handlers(adapters: &Adapters, storage: &Arc<dyn FileStorage>) -> Vec<Arc<dyn EventHandler>> {
    vec![
        Arc::new(LogNoteActivity),
        Arc::new(ReleaseFormerMember::new(Arc::new(
            ReleaseMemberHandler::new(adapters.activities.clone(), Arc::new(SystemClock)),
        ))),
        Arc::new(RemoveUnusedContent::new(Arc::new(RemoveBlobHandler::new(
            storage.clone(),
        )))),
    ]
}

/// Start the dispatchers; they stop when `cancel` fires.
pub async fn spawn(service: &Service, cancel: CancellationToken) -> anyhow::Result<TaskTracker> {
    let adapters = service.adapters().await?;
    let storage = service.storage().await?;
    Ok(outbox::spawn_dispatchers(
        adapters.outbox.clone(),
        handlers(adapters, storage),
        RetryPolicy::default(),
        service.wake(),
        POLL,
        cancel,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A process that serves only `event` must not generate or write a
    /// signing key: that would race the `http` process's own key file.
    #[tokio::test]
    async fn the_event_unit_never_touches_the_key_file() {
        let Some((service, dir)) = Service::for_test() else {
            return;
        };
        let cancel = CancellationToken::new();
        let tasks = spawn(&service, cancel.clone()).await.unwrap();
        cancel.cancel();
        tasks.close();
        tasks.wait().await;
        assert!(!service.config().default_key_file.exists());
        assert!(!dir.path().join("auth.key").exists());
    }
}
