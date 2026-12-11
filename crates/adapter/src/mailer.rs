//! Outbound email: the implementations of `app::mailer::Mailer`. SMTP is to
//! email what the S3 protocol is to storage: every provider speaks it, so
//! one adapter covers them all and switching provider is a change of
//! `SMTP_URL`. The service picks one from the environment.
mod mailer_log;
mod mailer_memory;
mod mailer_smtp;

pub use mailer_log::MailerLog;
pub use mailer_memory::MailerMemory;
pub use mailer_smtp::MailerSmtp;
