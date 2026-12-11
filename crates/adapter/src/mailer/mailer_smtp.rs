//! Email over SMTP (`lettre`), to any provider.
use app::mailer::{EmailAddress, MailError, Mailer, OutgoingEmail};
use lettre::{
    Address, AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor,
    message::{Mailbox, MultiPart, SinglePart},
};

/// `SMTP_URL`: `smtps://user:password@host:465` (TLS from the first byte) or
/// `smtp://user:password@host:587?tls=required` (STARTTLS). Percent-encode
/// special characters in the password. `MAIL_FROM`: `Name <addr@domain>`.
///
/// Build it from inside the tokio runtime (the connection pool starts a
/// background task).
pub struct MailerSmtp {
    transport: AsyncSmtpTransport<Tokio1Executor>,
    from: Mailbox,
}

impl MailerSmtp {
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

fn mailbox(to: &EmailAddress) -> Result<Mailbox, MailError> {
    let address = to
        .address()
        .parse::<Address>()
        .map_err(|_| MailError::InvalidAddress)?;
    Ok(Mailbox::new(to.name().map(str::to_owned), address))
}

#[async_trait::async_trait]
impl Mailer for MailerSmtp {
    async fn send(&self, email: &OutgoingEmail) -> Result<(), MailError> {
        let mut builder = Message::builder()
            .from(self.from.clone())
            .to(mailbox(&email.to)?)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_keeps_its_display_name() {
        let to = EmailAddress::parse("Ana <ana@example.es>").unwrap();
        assert_eq!(mailbox(&to).unwrap().to_string(), "Ana <ana@example.es>");
    }

    #[tokio::test]
    async fn configuration_errors_never_echo_credentials() {
        assert!(MailerSmtp::new("smtp://localhost:1025", "Hub <hub@example.es>").is_ok());
        assert!(
            MailerSmtp::new("smtp://localhost:1025", "not an address")
                .err()
                .unwrap()
                .contains("MAIL_FROM")
        );
        let err = MailerSmtp::new("http://u:secret@host", "Hub <hub@example.es>")
            .err()
            .unwrap();
        assert!(!err.contains("secret"), "{err}");
    }
}
