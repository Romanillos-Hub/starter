//! Outbound email (hub common): one port, SMTP as the transport.
//!
//! SMTP is to email what the S3 protocol is to storage: every provider
//! speaks it, so one adapter covers them all and switching provider is a
//! change of `SMTP_URL`.
//!
//! Send email from an EVENT HANDLER, not inside the request that caused it:
//! a slow or failing mail server must not fail the user's action, and the
//! outbox gives retries for free. Delivery is at-least-once, so a retry can
//! occasionally send the same message twice; pass the event id as
//! `idempotency_key` so duplicates at least carry the same Message-ID.
use std::sync::{Arc, Mutex};

use lettre::{
    AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor,
    message::{Mailbox, MultiPart, SinglePart},
};
use uuid::Uuid;

pub type BoxError = Box<dyn std::error::Error + Send + Sync>;

#[derive(Debug, thiserror::Error)]
pub enum MailError {
    #[error("email address is not valid")]
    InvalidAddress,
    /// The server refused the message for good (bad recipient, rejected
    /// content). Retrying will not help.
    #[error("email permanently rejected")]
    Permanent(#[source] BoxError),
    /// Connection problems, timeouts, "try again later". Worth retrying.
    #[error("email could not be sent right now")]
    Transient(#[source] BoxError),
}

/// A syntactically valid address, optionally with a display name
/// (`Ana <ana@example.es>`).
#[derive(Debug, Clone, PartialEq)]
pub struct EmailAddress(Mailbox);

impl EmailAddress {
    pub fn parse(raw: &str) -> Result<Self, MailError> {
        raw.trim()
            .parse::<Mailbox>()
            .map(Self)
            .map_err(|_| MailError::InvalidAddress)
    }
    pub fn address(&self) -> String {
        self.0.email.to_string()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct OutgoingEmail {
    pub to: EmailAddress,
    pub subject: String,
    /// Always required: plain text is what spam filters, screen readers and
    /// terminals read.
    pub text: String,
    /// Optional HTML alternative.
    pub html: Option<String>,
    /// Usually the id of the event being handled.
    pub idempotency_key: Option<Uuid>,
}

#[async_trait::async_trait]
pub trait Mailer: Send + Sync {
    async fn send(&self, email: &OutgoingEmail) -> Result<(), MailError>;

    /// Is the mail server reachable and accepting our credentials? Mailers
    /// with nothing to connect to are always fine.
    async fn check(&self) -> Result<(), MailError> {
        Ok(())
    }
}

/// `/health` check for outbound email. Not critical: emails are sent from
/// event handlers and are retried, so a mail outage delays them only.
pub struct MailerHealth(pub Arc<dyn Mailer>);

#[async_trait::async_trait]
impl crate::health::HealthCheck for MailerHealth {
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

/// The hub rule, mirroring `DATABASE_URL`: SMTP when `SMTP_URL` is set,
/// otherwise emails are logged instead of sent, and startup says so.
///
/// `SMTP_URL`: `smtps://user:password@host:465` (TLS from the first byte) or
/// `smtp://user:password@host:587?tls=required` (STARTTLS). Percent-encode
/// special characters in the password. `MAIL_FROM`: `Name <addr@domain>`.
///
/// Call it from inside the tokio runtime (the SMTP connection pool starts a
/// background task).
pub fn connect(smtp_url: Option<&str>, mail_from: Option<&str>) -> Result<Arc<dyn Mailer>, String> {
    if let Some(url) = smtp_url.map(str::trim).filter(|u| !u.is_empty()) {
        let from = mail_from.ok_or("SMTP_URL is set, so MAIL_FROM is required")?;
        let mailer = SmtpMailer::new(url, from)?;
        // Never log the URL: it contains the password.
        tracing::info!(transport = "smtp", "outbound email ready");
        Ok(Arc::new(mailer))
    } else {
        tracing::warn!("SMTP_URL is not set; emails will be logged, not sent");
        Ok(Arc::new(LogMailer))
    }
}

pub struct SmtpMailer {
    transport: AsyncSmtpTransport<Tokio1Executor>,
    from: Mailbox,
}

impl SmtpMailer {
    pub fn new(smtp_url: &str, mail_from: &str) -> Result<Self, String> {
        let from = mail_from
            .parse::<Mailbox>()
            .map_err(|e| format!("MAIL_FROM is not valid: {e}"))?;
        // The error is deliberately not included: it can echo the URL.
        let transport = AsyncSmtpTransport::<Tokio1Executor>::from_url(smtp_url)
            .map_err(|_| "SMTP_URL is not a valid smtp:// or smtps:// URL".to_owned())?
            .build();
        Ok(Self { transport, from })
    }
}

#[async_trait::async_trait]
impl Mailer for SmtpMailer {
    async fn send(&self, email: &OutgoingEmail) -> Result<(), MailError> {
        let mut builder = Message::builder()
            .from(self.from.clone())
            .to(email.to.0.clone())
            .subject(&email.subject);
        if let Some(key) = email.idempotency_key {
            let domain = self.from.email.domain();
            builder = builder.message_id(Some(format!("<{key}@{domain}>")));
        }
        let message = match &email.html {
            Some(html) => builder.multipart(MultiPart::alternative_plain_html(
                email.text.clone(),
                html.clone(),
            )),
            None => builder.singlepart(SinglePart::plain(email.text.clone())),
        }
        .map_err(|e| MailError::Permanent(e.into()))?;

        match self.transport.send(message).await {
            Ok(_) => Ok(()),
            Err(e) if e.is_permanent() => Err(MailError::Permanent(e.into())),
            Err(e) => Err(MailError::Transient(e.into())),
        }
    }

    async fn check(&self) -> Result<(), MailError> {
        match self.transport.test_connection().await {
            Ok(true) => Ok(()),
            Ok(false) => Err(MailError::Transient(
                "SMTP server did not accept the connection".into(),
            )),
            Err(e) => Err(MailError::Transient(e.into())),
        }
    }
}

/// Development default: nothing leaves the machine. The body is logged at
/// `debug` (it may contain links you need locally, and personal data you do
/// not want in normal logs).
pub struct LogMailer;

#[async_trait::async_trait]
impl Mailer for LogMailer {
    async fn send(&self, email: &OutgoingEmail) -> Result<(), MailError> {
        tracing::info!(to = %email.to.address(), subject = %email.subject, "email not sent (no SMTP_URL)");
        tracing::debug!(text = %email.text, "email body");
        Ok(())
    }
}

/// Test double: records what would have been sent.
#[derive(Default)]
pub struct MemoryMailer {
    sent: Mutex<Vec<OutgoingEmail>>,
}

impl MemoryMailer {
    pub fn sent(&self) -> Vec<OutgoingEmail> {
        self.sent.lock().unwrap().clone()
    }
}

#[async_trait::async_trait]
impl Mailer for MemoryMailer {
    async fn send(&self, email: &OutgoingEmail) -> Result<(), MailError> {
        self.sent.lock().unwrap().push(email.clone());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_validated() {
        assert_eq!(
            EmailAddress::parse(" Ana <ana@example.es> ")
                .unwrap()
                .address(),
            "ana@example.es"
        );
        assert!(EmailAddress::parse("ana@example.es").is_ok());
        for bad in ["", "ana", "ana@", "@example.es", "a b@example.es"] {
            assert!(EmailAddress::parse(bad).is_err(), "{bad:?}");
        }
    }

    // Building the SMTP connection pool needs a tokio runtime, as in `main`.
    #[tokio::test]
    async fn configuration_rules() {
        assert!(connect(None, None).is_ok(), "no SMTP_URL: log-only mailer");
        assert!(connect(Some(""), None).is_ok());
        let err = connect(Some("smtp://u:p@localhost:1025"), None)
            .err()
            .unwrap();
        assert!(err.contains("MAIL_FROM"));
        let err = connect(Some("http://u:secret@host"), Some("Hub <hub@example.es>"))
            .err()
            .unwrap();
        assert!(
            !err.contains("secret"),
            "config errors must not echo credentials"
        );
        assert!(connect(Some("smtp://localhost:1025"), Some("Hub <hub@example.es>")).is_ok());
    }
}
