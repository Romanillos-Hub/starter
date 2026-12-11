//! `/health` checks for the ports whose traits live in the app: they wrap
//! whichever implementation the service chose, so they are wiring, not
//! adapters.
use std::sync::Arc;

use app::mailer::Mailer;
use common::health::HealthCheck;

type BoxError = Box<dyn std::error::Error + Send + Sync>;

/// Outbound email. Not critical: emails are sent from event handlers and
/// are retried, so a mail outage delays them only.
pub struct MailerHealth(pub Arc<dyn Mailer>);

#[async_trait::async_trait]
impl HealthCheck for MailerHealth {
    fn name(&self) -> &'static str {
        "email"
    }
    fn critical(&self) -> bool {
        false
    }
    async fn check(&self) -> Result<(), BoxError> {
        self.0.check().await.map_err(Into::into)
    }
}
