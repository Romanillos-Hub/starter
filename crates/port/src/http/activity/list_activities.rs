//! `GET /activities?filter[organization]=`: what an organization plans, in the
//! order the client asks for.
use app::query::{ActivitySort, ListActivities};
use axum::extract::State;
use common::{
    auth::AuthActor,
    error::ApiError,
    jsonapi::{Document, Parameters},
    paginate::Sort,
};

use super::activity_resource::{ActivityResource, activity_resource};
use crate::http::membership::{MembershipResource, membership_resource};

use crate::http::HttpState;

const SOONEST_FIRST: Sort<ActivitySort> = Sort {
    field: ActivitySort::StartsAt,
    descending: false,
};

pub(super) async fn handle(
    State(state): State<HttpState>,
    AuthActor(actor): AuthActor,
    parameters: Parameters,
) -> Result<Document<Vec<ActivityResource>, MembershipResource>, ApiError> {
    let query = ListActivities {
        organization: parameters.required_filter("organization")?,
        actor,
        state: parameters.filter("state")?,
        page: parameters.sorted_page(SOONEST_FIRST)?,
        with_leaders: parameters.include(&["leader"])?.has("leader"),
    };
    let found = state.app.query.list_activities.handle(query).await?;
    let included = found
        .leaders
        .map(|leaders| leaders.into_iter().map(membership_resource).collect());
    Ok(parameters
        .document(found.page, activity_resource)
        .with_included(included))
}
