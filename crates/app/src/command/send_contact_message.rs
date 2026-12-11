//! Use cases of the public site. There is one: deliver a contact message.
//!
//! The command composes the email itself and sends it through the
//! [`Mailer`] port, to the team's address from configuration (`CONTACT_TO`).
//! With no address configured, it says in the log that a message arrived,
//! and who from, but never logs what it says (personal data).
//!
//! The message is sent inside the request, not through the outbox: there is
//! nothing to store (keeping strangers' messages in the database would need
//! a retention policy), and when sending fails the person is still on the
//! page, is told so, and keeps what they wrote. This bends the hub rule
//! "email from an event handler" on purpose.
use std::sync::Arc;

use domain::contact::ContactMessage;

use crate::mailer::{EmailAddress, MailError, Mailer, OutgoingEmail};

#[derive(Debug, thiserror::Error)]
#[error("the contact message could not be delivered")]
pub struct SendError(#[source] pub MailError);

pub struct SendContactMessage {
    mailer: Arc<dyn Mailer>,
    to: Option<EmailAddress>,
}

impl SendContactMessage {
    /// `to`: where the team reads contact messages; `None` only logs them.
    pub fn new(mailer: Arc<dyn Mailer>, to: Option<EmailAddress>) -> Self {
        if to.is_none() {
            tracing::warn!(
                "CONTACT_TO is not set; contact messages are only logged, never delivered"
            );
        }
        Self { mailer, to }
    }

    pub async fn handle(&self, message: &ContactMessage) -> Result<(), SendError> {
        let Some(to) = &self.to else {
            tracing::warn!(
                from = message.email(),
                "contact message received but not delivered (CONTACT_TO is not set)"
            );
            return Ok(());
        };
        self.mailer
            .send(&email_for(to, message))
            .await
            .map_err(SendError)
    }
}

/// The email the team receives. The sender's address is in the text, not
/// in Reply-To: the mailer port has no Reply-To, and a forged one would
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

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    /// The app cannot use `adapter::mailer::MailerMemory` (Cargo forbids
    /// app -> adapter), so its tests keep their own recorder.
    #[derive(Default)]
    struct Recorder(Mutex<Vec<OutgoingEmail>>);

    #[async_trait::async_trait]
    impl Mailer for Recorder {
        async fn send(&self, email: &OutgoingEmail) -> Result<(), MailError> {
            self.0.lock().unwrap().push(email.clone());
            Ok(())
        }
    }

    fn message() -> ContactMessage {
        ContactMessage::new("Ana", "ana@example.es", "Quiero colaborar").unwrap()
    }

    #[tokio::test]
    async fn a_message_becomes_an_email_to_the_team_with_the_senders_address() {
        let mailer = Arc::new(Recorder::default());
        let to = EmailAddress::parse("hola@example.org").unwrap();
        let command = SendContactMessage::new(mailer.clone(), Some(to));
        command.handle(&message()).await.unwrap();
        let sent = mailer.0.lock().unwrap().clone();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].to.address(), "hola@example.org");
        assert_eq!(sent[0].subject, "Mensaje de contacto de Ana");
        assert!(sent[0].text.contains("ana@example.es"));
        assert!(sent[0].text.contains("Quiero colaborar"));
    }

    #[tokio::test]
    async fn without_an_address_nothing_is_sent() {
        let mailer = Arc::new(Recorder::default());
        let command = SendContactMessage::new(mailer.clone(), None);
        command.handle(&message()).await.unwrap();
        assert!(mailer.0.lock().unwrap().is_empty());
    }
}
