//! `PATCH /activities/{id}`: change what is sent and keep the rest.
use app::{command::EditActivity, io::ActivityView};
use axum::extract::{Path, State, rejection::PathRejection};
use common::{
    auth::AuthActor,
    error::{ApiError, InvalidAttributes},
    jsonapi::{Document, RequestDocument, nullable, present},
};
use domain::activity::{ActivityChanges, ActivityError, ActivityId, ActivityTitle, Places};
use serde::Deserialize;

use super::{
    SentMoment,
    activity_resource::{ACTIVITIES, ActivityResource, activity_resource},
    located,
};
use crate::http::membership::MEMBERSHIPS;

use crate::http::HttpState;

/// The attributes of `EditActivityDocument`. `endsAt` is the one that can be
/// emptied, so it tells absent (`None`) from `null` (`Some(None)`).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct EditActivityAttributes {
    #[serde(default, deserialize_with = "present")]
    title: Option<String>,
    #[serde(default, deserialize_with = "present")]
    starts_at: Option<SentMoment>,
    #[expect(clippy::option_option, reason = "absent, null and a value")]
    #[serde(default, deserialize_with = "nullable")]
    ends_at: Option<Option<SentMoment>>,
    #[serde(default, deserialize_with = "present")]
    places: Option<u32>,
}

pub(super) async fn handle(
    State(state): State<HttpState>,
    AuthActor(actor): AuthActor,
    id: Result<Path<ActivityId>, PathRejection>,
    mut document: RequestDocument,
) -> Result<Document<ActivityResource>, ApiError> {
    let Path(id) = id.map_err(ApiError::invalid_request)?;
    let sent = document.relationships(&ACTIVITIES, &["leader"])?;
    let leader = sent.optional("leader", &MEMBERSHIPS)?;
    let sent: EditActivityAttributes = document.update(&ACTIVITIES, id)?;

    let mut invalid = InvalidAttributes::default();
    let title = sent.title.as_deref().map(ActivityTitle::new).transpose();
    let title = invalid.check("title", title);
    let starts_at = sent.starts_at.map(SentMoment::check).transpose();
    let starts_at = invalid.check("startsAt", starts_at);
    let ends_at = sent
        .ends_at
        .map(|end| end.map(SentMoment::check).transpose());
    let ends_at = invalid.check("endsAt", ends_at.transpose());
    let places = sent.places.map(Places::new).transpose();
    let places = invalid.check("places", places);
    let (Some(title), Some(starts_at), Some(ends_at), Some(places)) =
        (title, starts_at, ends_at, places)
    else {
        return Err(invalid.into());
    };
    // Which of the two dates is wrong: the one that was sent.
    let wrong_date = if ends_at.is_some() {
        "/data/attributes/endsAt"
    } else {
        "/data/attributes/startsAt"
    };
    let cmd = EditActivity {
        activity_id: id,
        actor,
        changes: ActivityChanges {
            title,
            starts_at,
            ends_at,
            places,
            leader,
        },
    };
    let activity = state.app.command.edit_activity.handle(cmd).await;
    let activity = activity.map_err(|e| match e {
        ActivityError::EndsBeforeStart => ApiError::from(e).at(wrong_date),
        e => located(e),
    })?;
    Ok(Document::new(activity_resource(ActivityView::from(
        &activity,
    ))))
}
