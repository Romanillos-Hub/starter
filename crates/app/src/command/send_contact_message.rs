//! Use cases of the public site. There is one: deliver a contact message.
//!
//! Where the message goes is a port the server wires ([`ContactSender`]):
//! an email to the address in `CONTACT_TO` in a project, a memory list in
//! tests, the log when nothing is configured.
//!
//! The message is sent inside the request, not through the outbox: there is
//! nothing to store (keeping strangers' messages in the database would need
//! a retention policy), and when sending fails the person is still on the
//! page, is told so, and keeps what they wrote. This bends the hub rule
//! "email from an event handler" on purpose.
use std::sync::Arc;

use domain::contact::ContactMessage;

#[derive(Debug, thiserror::Error)]
#[error("the contact message could not be delivered")]
pub struct SendError(#[source] pub Box<dyn std::error::Error + Send + Sync>);

#[async_trait::async_trait]
pub trait ContactSender: Send + Sync {
    async fn send(&self, message: &ContactMessage) -> Result<(), SendError>;
}

pub struct SendContactMessage {
    sender: Arc<dyn ContactSender>,
}

impl SendContactMessage {
    pub fn new(sender: Arc<dyn ContactSender>) -> Self {
        Self { sender }
    }

    pub async fn handle(&self, message: &ContactMessage) -> Result<(), SendError> {
        self.sender.send(message).await
    }
}
