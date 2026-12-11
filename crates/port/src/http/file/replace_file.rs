//! `PUT /files/{id}/content`: replace the bytes of a file.
use app::command::ReplaceFile;
use axum::{
    extract::{Multipart, Path, State, multipart::MultipartRejection, rejection::PathRejection},
    http::StatusCode,
};
use common::{auth::AuthActor, error::ApiError};
use domain::file::{FileId, FileName};
use uuid::Uuid;

use super::read_upload_form::read_upload_form;
use crate::http::HttpState;

pub(super) async fn handle(
    State(state): State<HttpState>,
    AuthActor(actor): AuthActor,
    id: Result<Path<Uuid>, PathRejection>,
    multipart: Result<Multipart, MultipartRejection>,
) -> Result<StatusCode, ApiError> {
    let Path(id) = id.map_err(ApiError::invalid_request)?;
    let form = read_upload_form(multipart, state.file.max_bytes).await?;
    let file = form.file.expect("read_upload guarantees the file");
    let cmd = ReplaceFile {
        file_id: FileId::from_uuid(id),
        actor,
        name: FileName::new(&file.file_name)?,
        bytes: file.bytes,
    };
    state.app.command.replace_file.handle(cmd).await?;
    Ok(StatusCode::NO_CONTENT)
}
