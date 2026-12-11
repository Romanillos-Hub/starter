//! The test double: records what would have been sent.
use std::sync::Mutex;

use app::mailer::{MailError, Mailer, OutgoingEmail};

/// Keeps every email in memory; `failing()` makes every send fail as a
/// mail outage would (transient).
#[derive(Default)]
pub struct MailerMemory {
    sent: Mutex<Vec<OutgoingEmail>>,
    failing: bool,
}

impl MailerMemory {
    pub fn failing() -> Self {
        Self {
            failing: true,
            ..Self::default()
        }
    }

    pub fn sent(&self) -> Vec<OutgoingEmail> {
        self.sent.lock().expect("lock").clone()
    }
}

#[async_trait::async_trait]
impl Mailer for MailerMemory {
    async fn send(&self, email: &OutgoingEmail) -> Result<(), MailError> {
        if self.failing {
            return Err(MailError::Transient("memory mailer set to fail".into()));
        }
        self.sent.lock().expect("lock").push(email.clone());
        Ok(())
    }
}
