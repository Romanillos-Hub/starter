//! Where contact messages can go besides email (the project's server wires
//! email through its own mailer: see `references/public-site.md`).
use std::sync::{Arc, Mutex};

use app::command::{ContactSender, SendError};
use common::email::{EmailAddress, MailError, Mailer, OutgoingEmail};
use domain::contact::ContactMessage;

/// Keeps messages in memory. For tests; `failing` makes every send fail.
#[derive(Default)]
pub struct MemoryContactSender {
    sent: Mutex<Vec<ContactMessage>>,
    failing: bool,
}

impl MemoryContactSender {
    pub fn failing() -> Self {
        Self {
            failing: true,
            ..Self::default()
        }
    }
    pub fn sent(&self) -> Vec<ContactMessage> {
        self.sent.lock().expect("lock").clone()
    }
}

#[async_trait::async_trait]
impl ContactSender for MemoryContactSender {
    async fn send(&self, message: &ContactMessage) -> Result<(), SendError> {
        if self.failing {
            return Err(SendError("memory sender set to fail".into()));
        }
        self.sent.lock().expect("lock").push(message.clone());
        Ok(())
    }
}

/// The default with nothing configured: says in the log that a message
/// arrived, and who from, but never logs what it says (personal data).
pub struct LogContactSender;

impl LogContactSender {
    pub fn new() -> Self {
        tracing::warn!("CONTACT_TO is not set; contact messages are only logged, never delivered");
        Self
    }
}

impl Default for LogContactSender {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait::async_trait]
impl ContactSender for LogContactSender {
    async fn send(&self, message: &ContactMessage) -> Result<(), SendError> {
        tracing::warn!(
            from = message.email(),
            "contact message received but not delivered (CONTACT_TO is not set)"
        );
        Ok(())
    }
}

/// Contact-form messages by email, over the common mailer (`SMTP_URL`), to
/// `CONTACT_TO`.
pub struct MailContactSender {
    mailer: Arc<dyn Mailer>,
    to: EmailAddress,
}

impl MailContactSender {
    pub fn new(mailer: Arc<dyn Mailer>, to: &str) -> Result<Self, MailError> {
        Ok(Self {
            mailer,
            to: EmailAddress::parse(to)?,
        })
    }
}

/// The email the team receives. The sender's address is in the text, not
/// in Reply-To: common's email has no Reply-To, and a forged one would
/// make the team answer a stranger without noticing.
fn email_for(to: &EmailAddress, message: &ContactMessage) -> OutgoingEmail {
    OutgoingEmail {
        to: to.clone(),
        subject: format!("Mensaje de contacto de {}", message.name()),
        text: format!(
            "{name} <{email}> ha escrito desde el formulario de contacto de la web:\n\n{body}\n\n\
             Para responder, escribe a {email}.\n",
            name = message.name(),
            email = message.email(),
            body = message.message(),
        ),
        html: None,
        idempotency_key: None,
    }
}

#[async_trait::async_trait]
impl ContactSender for MailContactSender {
    async fn send(&self, message: &ContactMessage) -> Result<(), SendError> {
        self.mailer
            .send(&email_for(&self.to, message))
            .await
            .map_err(|e| SendError(Box::new(e)))
    }
}

#[cfg(test)]
mod tests {
    use common::email::MemoryMailer;

    use super::*;

    #[tokio::test]
    async fn a_message_becomes_an_email_to_the_team_with_the_senders_address() {
        let mailer = Arc::new(MemoryMailer::default());
        let sender = MailContactSender::new(mailer.clone(), "hola@example.org").unwrap();
        let message = ContactMessage::new("Ana", "ana@example.es", "Quiero colaborar").unwrap();
        sender.send(&message).await.unwrap();
        let sent = mailer.sent();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].to.address(), "hola@example.org");
        assert_eq!(sent[0].subject, "Mensaje de contacto de Ana");
        assert!(sent[0].text.contains("ana@example.es"));
        assert!(sent[0].text.contains("Quiero colaborar"));
    }
}
