//! HTTP port for `api/openapi/file.yaml` (nested under `/api` by the
//! service). Handlers translate, call the application, translate back.
//!
//! Uploads are `multipart/form-data`, read with a size cap (`common::file`).
//! The bytes are never served by the authenticated API itself: `GET
//! /files/{id}/links` checks access and signs two short-lived paths
//! (download, and view for types a browser can show safely), and `GET
//! /files/{id}/content/{token}` serves the bytes to whoever holds one. That
//! is what lets an `<img>` or a plain link fetch a file without a bearer
//! token, on this origin, under the app's strict security policy.
mod delete_file;
mod get_file;
mod get_file_content;
mod get_file_links;
mod list_files;
mod replace_file;
mod upload_file;
pub mod wire;

use std::{
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use app::io::FileView;
use axum::{
    Router,
    extract::{DefaultBodyLimit, Multipart, multipart::MultipartRejection},
    routing::{get, put},
};
use common::{
    error::ApiError,
    file::{self, Disposition, LinkSigner, UploadError, UploadForm},
};
use domain::{Actor, Role, UserId, file::FileError};
use uuid::Uuid;

use self::wire::FileResponse;
use super::HttpState;

/// How long a signed link works. Long enough to load a page and click,
/// short enough that a link copied out of the page is soon worthless.
pub const LINK_LIFETIME: Duration = Duration::from_mins(5);

/// What the port needs besides the application.
#[derive(Clone)]
pub struct FileHttpConfig {
    links: LinkSigner,
    max_bytes: usize,
    link_lifetime: Duration,
    /// Where the server nests this router; links are absolute paths.
    base_path: String,
    /// Unix seconds; replaced in tests to see links expire.
    now: Arc<dyn Fn() -> u64 + Send + Sync>,
}

impl FileHttpConfig {
    pub fn new(links: LinkSigner, max_bytes: usize) -> Self {
        Self {
            links,
            max_bytes,
            link_lifetime: LINK_LIFETIME,
            base_path: "/api".to_owned(),
            now: Arc::new(|| {
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map_or(0, |d| d.as_secs())
            }),
        }
    }

    #[must_use]
    pub fn with_clock(mut self, now: impl Fn() -> u64 + Send + Sync + 'static) -> Self {
        self.now = Arc::new(now);
        self
    }
}

/// The paths are the API contract (plural, as in the spec).
pub fn router(config: &FileHttpConfig) -> Router<HttpState> {
    // axum's default body limit (2 MiB) would answer first, without the hub
    // error shape; `read_upload` enforces the real cap.
    let upload_limit = DefaultBodyLimit::max(config.max_bytes + 64 * 1024);
    Router::new()
        .route(
            "/files",
            get(list_files::handle)
                .post(upload_file::handle)
                .layer(upload_limit),
        )
        .route(
            "/files/{id}",
            get(get_file::handle).delete(delete_file::handle),
        )
        .route(
            "/files/{id}/content",
            put(replace_file::handle).layer(upload_limit),
        )
        .route("/files/{id}/links", get(get_file_links::handle))
        .route("/files/{id}/content/{token}", get(get_file_content::handle))
}

async fn read_form(
    multipart: Result<Multipart, MultipartRejection>,
    max_bytes: usize,
) -> Result<UploadForm, ApiError> {
    let mut multipart = multipart.map_err(ApiError::invalid_request)?;
    file::read_upload(&mut multipart, "file", max_bytes)
        .await
        .map_err(|e| match e {
            UploadError::TooLarge { max } => FileError::TooLarge { max: max as u64 }.into(),
            UploadError::Empty => FileError::Empty.into(),
            UploadError::MissingFile(_) => FileError::Missing.into(),
            UploadError::Malformed => ApiError::invalid_request(e),
        })
}

/// What a signed link says: which file, for whom, shown or saved. Written
/// as `<file>|<user>|<a or m>|<i or a>`; only this module reads it back.
struct LinkClaims {
    file: Uuid,
    actor: Actor,
    disposition: Disposition,
}

impl LinkClaims {
    fn encode(&self) -> String {
        let role = match self.actor.role {
            Role::Admin => 'a',
            Role::Member => 'm',
        };
        let disposition = match self.disposition {
            Disposition::Inline => 'i',
            Disposition::Attachment => 'a',
        };
        format!(
            "{}|{}|{role}|{disposition}",
            self.file,
            self.actor.id.as_uuid()
        )
    }

    fn decode(raw: &str) -> Option<Self> {
        let mut parts = raw.split('|');
        let file = Uuid::parse_str(parts.next()?).ok()?;
        let user = Uuid::parse_str(parts.next()?).ok()?;
        let role = match parts.next()? {
            "a" => Role::Admin,
            "m" => Role::Member,
            _ => return None,
        };
        let disposition = match parts.next()? {
            "i" => Disposition::Inline,
            "a" => Disposition::Attachment,
            _ => return None,
        };
        parts.next().is_none().then_some(Self {
            file,
            actor: Actor {
                id: UserId::from_uuid(user),
                role,
            },
            disposition,
        })
    }
}

/// Read model -> wire type, field by field.
fn to_wire(file: FileView) -> FileResponse {
    FileResponse {
        id: file.id,
        previewable: file::can_show_inline(&file.content_type),
        name: file.name,
        content_type: file.content_type,
        size: file.size,
        owner_id: file.owner_id,
        uploaded_at: file.uploaded_at,
        updated_at: file.updated_at,
    }
}
