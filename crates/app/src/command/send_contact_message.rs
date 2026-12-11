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
