//! What the public site knows as business: a message someone sends through
//! the contact form. Built only through [`ContactMessage::new`], so a message
//! that exists is a valid one.

/// Why a contact message was refused. The slug is what the form shows,
/// through the template's own sentence for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ContactError {
    #[error("name is required")]
    NameRequired,
    #[error("name is too long")]
    NameTooLong,
    #[error("email is not valid")]
    EmailInvalid,
    #[error("message is required")]
    MessageRequired,
    #[error("message is too long")]
    MessageTooLong,
}

impl ContactError {
    pub fn slug(self) -> &'static str {
        match self {
            Self::NameRequired => "contact.name_required",
            Self::NameTooLong => "contact.name_too_long",
            Self::EmailInvalid => "contact.email_invalid",
            Self::MessageRequired => "contact.message_required",
            Self::MessageTooLong => "contact.message_too_long",
        }
    }

    /// The form field the error belongs to.
    pub fn field(self) -> &'static str {
        match self {
            Self::NameRequired | Self::NameTooLong => "name",
            Self::EmailInvalid => "email",
            Self::MessageRequired | Self::MessageTooLong => "message",
        }
    }
}

pub const NAME_MAX: usize = 120;
pub const EMAIL_MAX: usize = 254;
pub const MESSAGE_MAX: usize = 5000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContactMessage {
    name: String,
    email: String,
    message: String,
}

impl ContactMessage {
    /// Every rule broken, not only the first, so the form can mark each field.
    pub fn new(name: &str, email: &str, message: &str) -> Result<Self, Vec<ContactError>> {
        let (name, email, message) = (name.trim(), email.trim(), message.trim());
        let mut errors = Vec::new();
        if name.is_empty() {
            errors.push(ContactError::NameRequired);
        } else if name.chars().count() > NAME_MAX {
            errors.push(ContactError::NameTooLong);
        }
        if !is_plausible_email(email) {
            errors.push(ContactError::EmailInvalid);
        }
        if message.is_empty() {
            errors.push(ContactError::MessageRequired);
        } else if message.chars().count() > MESSAGE_MAX {
            errors.push(ContactError::MessageTooLong);
        }
        if errors.is_empty() {
            Ok(Self {
                name: name.to_owned(),
                email: email.to_owned(),
                message: message.to_owned(),
            })
        } else {
            Err(errors)
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn email(&self) -> &str {
        &self.email
    }
    pub fn message(&self) -> &str {
        &self.message
    }
}

/// Enough to catch typos; the real check is whether a reply arrives.
fn is_plausible_email(email: &str) -> bool {
    if email.len() > EMAIL_MAX || email.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    match email.split_once('@') {
        Some((local, domain)) => {
            !local.is_empty()
                && !domain.contains('@')
                && domain.contains('.')
                && !domain.starts_with('.')
                && !domain.ends_with('.')
        }
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_valid_message_is_trimmed() {
        let m = ContactMessage::new("  Ana ", " ana@example.es ", " Hola ").unwrap();
        assert_eq!(
            (m.name(), m.email(), m.message()),
            ("Ana", "ana@example.es", "Hola")
        );
    }

    #[test]
    fn every_broken_rule_is_reported() {
        let errors = ContactMessage::new("", "no-at-sign", "   ").unwrap_err();
        assert_eq!(
            errors,
            vec![
                ContactError::NameRequired,
                ContactError::EmailInvalid,
                ContactError::MessageRequired
            ]
        );
    }

    #[test]
    fn limits_are_counted_in_characters() {
        let long_name = "ñ".repeat(NAME_MAX); // 2 bytes each, still allowed
        assert!(ContactMessage::new(&long_name, "a@b.es", "x").is_ok());
        let too_long = "x".repeat(MESSAGE_MAX + 1);
        assert_eq!(
            ContactMessage::new("Ana", "a@b.es", &too_long).unwrap_err(),
            vec![ContactError::MessageTooLong]
        );
    }

    #[test]
    fn emails_with_spaces_or_no_domain_dot_are_refused() {
        for bad in ["a b@c.es", "a@b", "@b.es", "a@.es", "a@b.es.", "a@@b.es"] {
            assert!(!is_plausible_email(bad), "{bad}");
        }
    }
}
