use std::sync::Arc;

use adapter::mailer::MailerMemory;
use app::{command::SendContactMessage, mailer::EmailAddress};
use domain::contact::ContactMessage;

fn message() -> ContactMessage {
    ContactMessage::new("Ana", "ana@example.es", "Quiero colaborar").unwrap()
}

#[tokio::test]
async fn a_message_becomes_an_email_to_the_team_with_the_senders_address() {
    let mailer = Arc::new(MailerMemory::default());
    let to = EmailAddress::parse("hola@example.org").unwrap();
    let command = SendContactMessage::new(mailer.clone(), Some(to));
    command.handle(&message()).await.unwrap();
    let sent = mailer.sent();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].to.address(), "hola@example.org");
    assert_eq!(sent[0].subject, "Mensaje de contacto de Ana");
    assert!(sent[0].text.contains("ana@example.es"));
    assert!(sent[0].text.contains("Quiero colaborar"));
}

#[tokio::test]
async fn without_an_address_nothing_is_sent() {
    let mailer = Arc::new(MailerMemory::default());
    let command = SendContactMessage::new(mailer.clone(), None);
    command.handle(&message()).await.unwrap();
    assert_eq!(mailer.sent().len(), 0);
}

#[tokio::test]
async fn a_mailer_failure_is_reported() {
    let mailer = Arc::new(MailerMemory::failing());
    let to = EmailAddress::parse("hola@example.org").unwrap();
    let command = SendContactMessage::new(mailer, Some(to));
    assert!(command.handle(&message()).await.is_err());
}
