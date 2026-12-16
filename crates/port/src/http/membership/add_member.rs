//! `POST /memberships`: add someone who has an account to an organization.
use app::{command::AddMember, io::MembershipView};
use axum::{
    extract::{OriginalUri, State},
    response::Response,
};
use common::{
    auth::AuthActor,
    error::{ApiError, InvalidAttributes},
    jsonapi::{Document, RequestDocument},
};
use domain::{
    identity::Email,
    organization::{MemberRole, MembershipId, OrganizationError},
};
use serde::Deserialize;

use super::membership_resource::{MEMBERSHIPS, membership_resource};
use crate::http::organization::ORGANIZATIONS;

use crate::http::HttpState;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct AddMemberAttributes {
    email: String,
    role: SentRole,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
enum SentRole {
    Member,
    Manager,
}

pub(super) async fn handle(
    State(state): State<HttpState>,
    AuthActor(actor): AuthActor,
    OriginalUri(uri): OriginalUri,
    mut document: RequestDocument,
) -> Result<Response, ApiError> {
    // `organization` is the client's to say when creating: which one it is for.
    let sent = document.relationships(&MEMBERSHIPS, &["organization"])?;
    let organization = sent.one("organization", &ORGANIZATIONS)?;
    let (id, sent): (MembershipId, AddMemberAttributes) = document.create(&MEMBERSHIPS)?;
    let mut invalid = InvalidAttributes::default();
    // Nobody has an account with something that is not an email.
    let email = Email::parse(&sent.email).map_err(|_| OrganizationError::PersonUnknown);
    let Some(email) = invalid.check("email", email) else {
        return Err(invalid.into());
    };
    let cmd = AddMember {
        membership_id: id,
        actor,
        organization,
        email,
        role: match sent.role {
            SentRole::Member => MemberRole::Member,
            SentRole::Manager => MemberRole::Manager,
        },
    };
    let membership = state.app.command.add_member.handle(cmd).await;
    let membership = membership.map_err(|e| {
        let at = match e {
            OrganizationError::MembershipAlreadyExists => "/data/id",
            OrganizationError::NotFound => "/data/relationships/organization/data",
            OrganizationError::AlreadyMember | OrganizationError::PersonUnknown => {
                "/data/attributes/email"
            }
            e => return e.into(),
        };
        ApiError::from(e).at(at)
    })?;
    let view = MembershipView::from(&membership);
    Ok(Document::new(membership_resource(view)).created(&uri))
}
