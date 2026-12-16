//! `GET /memberships?filter[organization]=`: who is in an organization.
use app::query::ListMemberships;
use axum::extract::State;
use common::{
    auth::AuthActor,
    error::ApiError,
    jsonapi::{Document, Parameters},
};

use super::membership_resource::{MembershipResource, membership_resource};

use crate::http::HttpState;

pub(super) async fn handle(
    State(state): State<HttpState>,
    AuthActor(actor): AuthActor,
    parameters: Parameters,
) -> Result<Document<Vec<MembershipResource>>, ApiError> {
    let query = ListMemberships {
        organization: parameters.required_filter("organization")?,
        actor,
        page: parameters.page()?,
    };
    let memberships = state.app.query.list_memberships.handle(query).await?;
    Ok(parameters.document(memberships, membership_resource))
}
