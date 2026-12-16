//! HTTP port for `api/openapi/membership.yaml`: see `note.rs`.
mod add_member;
mod demote_member;
mod get_membership;
mod list_memberships;
mod membership_resource;
mod promote_member;
mod remove_member;

use axum::{
    Router,
    routing::{get, post},
};

pub(super) use membership_resource::{MEMBERSHIPS, MembershipResource, membership_resource};

use super::HttpState;

pub fn router() -> Router<HttpState> {
    Router::new()
        .route(
            "/memberships",
            get(list_memberships::handle).post(add_member::handle),
        )
        .route(
            "/memberships/{id}",
            get(get_membership::handle).delete(remove_member::handle),
        )
        .route("/memberships/{id}/promote", post(promote_member::handle))
        .route("/memberships/{id}/demote", post(demote_member::handle))
}
