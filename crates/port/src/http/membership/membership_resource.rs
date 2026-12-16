//! `MembershipResource` of `api/openapi/membership.yaml`.
use app::io::MembershipView;
use common::jsonapi::{Resource, ResourceType, ToOne};
use serde::Serialize;
use time::OffsetDateTime;

use crate::http::{identity::USERS, organization::ORGANIZATIONS};

pub(crate) const MEMBERSHIPS: ResourceType = ResourceType {
    name: "memberships",
    read_only: &["user", "createdAt", "updatedAt"],
};

pub(crate) type MembershipResource = Resource<MembershipAttributes, MembershipRelationships>;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MembershipAttributes {
    email: String,
    role: &'static str,
    #[serde(with = "time::serde::rfc3339")]
    created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    updated_at: OffsetDateTime,
}

#[derive(Debug, Serialize)]
pub(crate) struct MembershipRelationships {
    organization: ToOne,
    user: ToOne,
}

pub(crate) fn membership_resource(membership: MembershipView) -> MembershipResource {
    let attributes = MembershipAttributes {
        email: membership.email,
        role: membership.role.as_str(),
        created_at: membership.created_at,
        updated_at: membership.updated_at,
    };
    Resource::new(&MEMBERSHIPS, membership.id, attributes).with_relationships(
        MembershipRelationships {
            organization: ToOne::new(&ORGANIZATIONS, membership.organization_id),
            user: ToOne::new(&USERS, membership.user_id),
        },
    )
}
