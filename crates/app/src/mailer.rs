//! Outbound email: the port the use cases send through. The trait lives in
//! the app, not in the domain (no business rule is about how mail travels)
//! and not in the adapter crate (Cargo forbids app -> adapter): the app
//! declares what it needs, the adapters (`adapter::mailer`) provide it.
//!
//! Send email from an EVENT HANDLER, not inside the request that caused it:
//! a slow or failing mail server must not fail the user's action, and the
//! outbox gives retries for free. Delivery is at-least-once, so a retry can
//! occasionally send the same message twice; pass the event id as
//! `idempotency_key` so duplicates at least carry the same Message-ID.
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

/// A plausible address, optionally with a display name
/// (`Ana <ana@example.es>`). Enough to catch typos and to keep header
/// injection out (no control characters, no line breaks); the mailer
/// rejects what its transport cannot carry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmailAddress {
    name: Option<String>,
    address: String,
}

impl EmailAddress {
    pub fn parse(raw: &str) -> Result<Self, MailError> {
        let raw = raw.trim();
        if raw.chars().any(char::is_control) {
            return Err(MailError::InvalidAddress);
        }
        let (name, address) = match raw.strip_suffix('>').and_then(|r| r.split_once('<')) {
            Some((name, address)) => {
                let name = name.trim().trim_matches('"').trim();
                if name.contains(['<', '>', '"']) {
                    return Err(MailError::InvalidAddress);
                }
                ((!name.is_empty()).then(|| name.to_owned()), address.trim())
            }
            None => (None, raw),
        };
        let valid = address.len() <= 254
            && !address
                .chars()
                .any(|c| c.is_whitespace() || "<>\"(),;:".contains(c))
            && matches!(address.split_once('@'), Some((local, domain))
                if !local.is_empty() && domain.contains('.') && !domain.contains('@')
                    && !domain.starts_with('.') && !domain.ends_with('.'));
        if valid {
            Ok(Self {
                name,
                address: address.to_owned(),
            })
        } else {
            Err(MailError::InvalidAddress)
        }
    }

    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    pub fn address(&self) -> &str {
        &self.address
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_validated() {
        let named = EmailAddress::parse(" Ana <ana@example.es> ").unwrap();
        assert_eq!(
            (named.name(), named.address()),
            (Some("Ana"), "ana@example.es")
        );
        let quoted = EmailAddress::parse("\"Ana Pérez\" <ana@example.es>").unwrap();
        assert_eq!(quoted.name(), Some("Ana Pérez"));
        let bare = EmailAddress::parse("ana@example.es").unwrap();
        assert_eq!((bare.name(), bare.address()), (None, "ana@example.es"));
        for bad in [
            "",
            "ana",
            "ana@",
            "@example.es",
            "a b@example.es",
            "<ana@example.es",
            "Ana <ana@example.es>\r\nBcc: x@example.es",
            "ana@example.es\nBcc: x@example.es",
            "A<na <ana@example.es>",
        ] {
            assert!(EmailAddress::parse(bad).is_err(), "{bad:?}");
        }
    }
}
