//! Where contact messages can go besides email (the project's server wires
//! email through its own mailer: see `references/public-site.md`).
use std::sync::Mutex;

use crate::{
    app::{ContactSender, SendError},
    domain::ContactMessage,
};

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
