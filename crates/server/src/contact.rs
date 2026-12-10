//! Contact-form messages by email: the site's `ContactSender` port over the
//! common mailer (`SMTP_URL`), to `CONTACT_TO`. Only in `--kind site` projects.
use std::sync::Arc;

use common::email::{EmailAddress, MailError, Mailer, OutgoingEmail};
use site::{
    app::{ContactSender, SendError},
    domain::ContactMessage,
};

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
