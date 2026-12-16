//! `PUT /files/{id}/content`: replace the bytes of a file.
use app::{command::ReplaceFile, io::FileView};
use axum::extract::{
    Multipart, Path, State, multipart::MultipartRejection, rejection::PathRejection,
};
use common::{auth::AuthActor, error::ApiError, jsonapi::Document};
use domain::file::{FileId, FileName};

use super::{
    file_resource::{FileResource, file_resource},
    read_upload_form::read_upload_form,
};
use crate::http::HttpState;

pub(super) async fn handle(
    State(state): State<HttpState>,
    AuthActor(actor): AuthActor,
    id: Result<Path<FileId>, PathRejection>,
    multipart: Result<Multipart, MultipartRejection>,
) -> Result<Document<FileResource>, ApiError> {
    let Path(id) = id.map_err(ApiError::invalid_request)?;
    let form = read_upload_form(multipart, state.file.max_bytes).await?;
    let file = form.file.expect("read_upload guarantees the file");
    let cmd = ReplaceFile {
        file_id: id,
        actor,
        name: FileName::new(&file.file_name)?,
        bytes: file.bytes,
    };
    let file = state.app.command.replace_file.handle(cmd).await?;
    Ok(Document::new(file_resource(FileView::from(&file))))
}
