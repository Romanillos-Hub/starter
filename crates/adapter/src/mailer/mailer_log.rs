//! The development default, with no `SMTP_URL`: nothing leaves the machine.
use app::mailer::{MailError, Mailer, OutgoingEmail};

/// Logs instead of sending. The body is logged at `debug` (it may contain
/// links you need locally, and personal data you do not want in normal
/// logs).
pub struct MailerLog;

#[async_trait::async_trait]
impl Mailer for MailerLog {
    async fn send(&self, email: &OutgoingEmail) -> Result<(), MailError> {
        tracing::info!(to = %email.to.address(), subject = %email.subject, "email not sent (no SMTP_URL)");
        tracing::debug!(text = %email.text, "email body");
        Ok(())
    }
}
