//! `GET /files/{id}`: one file's facts.
use app::query::FileById;
use axum::{
    Json,
    extract::{Path, State, rejection::PathRejection},
};
use common::{auth::AuthActor, error::ApiError};
use domain::file::FileId;
use uuid::Uuid;

use super::{to_wire, wire::FileResponse};
use crate::http::HttpState;

pub(super) async fn handle(
    State(state): State<HttpState>,
    AuthActor(actor): AuthActor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<FileResponse>, ApiError> {
    let Path(id) = id.map_err(ApiError::invalid_request)?;
    let file = state
        .app
        .query
        .file_by_id
        .handle(FileById {
            file_id: FileId::from_uuid(id),
            actor,
        })
        .await?;
    Ok(Json(to_wire(file)))
}
