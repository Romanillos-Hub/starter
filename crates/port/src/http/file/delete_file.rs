//! `DELETE /files/{id}`: delete a file.
use app::command::DeleteFile;
use axum::{
    extract::{Path, State, rejection::PathRejection},
    http::StatusCode,
};
use common::{auth::AuthActor, error::ApiError};
use domain::file::FileId;
use uuid::Uuid;

use crate::http::HttpState;

pub(super) async fn handle(
    State(state): State<HttpState>,
    AuthActor(actor): AuthActor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<StatusCode, ApiError> {
    let Path(id) = id.map_err(ApiError::invalid_request)?;
    let cmd = DeleteFile {
        file_id: FileId::from_uuid(id),
        actor,
    };
    state.app.command.delete_file.handle(cmd).await?;
    Ok(StatusCode::NO_CONTENT)
}
