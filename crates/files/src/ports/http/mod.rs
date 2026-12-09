//! HTTP port for `api/openapi/files.yaml` (nested under `/api` by the
//! server). Handlers translate, call the application, translate back.
//!
//! Uploads are `multipart/form-data`, read with a size cap (`kit::files`).
//! The bytes are never served by the authenticated API itself: `GET
//! /files/{id}/links` checks access and signs two short-lived paths
//! (download, and view for types a browser can show safely), and `GET
//! /files/{id}/content/{token}` serves the bytes to whoever holds one. That
//! is what lets an `<img>` or a plain link fetch a file without a bearer
//! token, on this origin, under the app's strict security policy.
pub mod auth;
pub mod types;

use std::{
    collections::BTreeMap,
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use axum::{
    Json, Router,
    extract::{
        DefaultBodyLimit, Multipart, Path, Request, State, multipart::MultipartRejection,
        rejection::PathRejection,
    },
    http::{HeaderValue, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, put},
};
use kit::{
    files::{self, Disposition, LinkError, LinkSigner, UploadError, UploadForm},
    messaging::with_correlation_id,
};
use time::OffsetDateTime;
use uuid::Uuid;

use self::{
    auth::{AuthActor, Authenticator},
    types::{ErrorBody, FileLinksResponse, FileResponse},
};
use crate::{
    app::{
        Application,
        command::{DeleteFile, ReplaceFile, UploadFile},
        query::{FileById, FileContent, FileView, VisibleFiles},
    },
    domain::{Actor, ErrorKind, FileError, FileId, FileName, Role, UserId},
};

/// How long a signed link works. Long enough to load a page and click,
/// short enough that a link copied out of the page is soon worthless.
pub const LINK_LIFETIME: Duration = Duration::from_mins(5);

/// What the port needs besides the application.
#[derive(Clone)]
pub struct FilesHttpConfig {
    links: LinkSigner,
    max_bytes: usize,
    link_lifetime: Duration,
    /// Where the server nests this router; links are absolute paths.
    base_path: String,
    /// Unix seconds; replaced in tests to see links expire.
    now: Arc<dyn Fn() -> u64 + Send + Sync>,
}

impl FilesHttpConfig {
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

#[derive(Clone)]
pub struct HttpState {
    app: Arc<Application>,
    auth: Arc<dyn Authenticator>,
    config: FilesHttpConfig,
}

pub fn router(
    app: Arc<Application>,
    auth: Arc<dyn Authenticator>,
    config: FilesHttpConfig,
) -> Router {
    // axum's default body limit (2 MiB) would answer first, without the hub
    // error shape; `read_upload` enforces the real cap.
    let upload_limit = DefaultBodyLimit::max(config.max_bytes + 64 * 1024);
    Router::new()
        .route(
            "/files",
            get(list_files).post(upload_file).layer(upload_limit),
        )
        .route("/files/{id}", get(get_file).delete(delete_file))
        .route("/files/{id}/content", put(replace_file).layer(upload_limit))
        .route("/files/{id}/links", get(file_links))
        .route("/files/{id}/content/{token}", get(file_content))
        .layer(middleware::from_fn(correlation_id))
        .with_state(HttpState { app, auth, config })
}

// --- Handlers --------------------------------------------------------------

async fn upload_file(
    State(state): State<HttpState>,
    AuthActor(actor): AuthActor,
    multipart: Result<Multipart, MultipartRejection>,
) -> Result<Response, ApiError> {
    let form = read_form(multipart, state.config.max_bytes).await?;
    let id = form
        .field("id")
        .and_then(|id| Uuid::parse_str(id.trim()).ok())
        .ok_or_else(|| ApiError::invalid_request("the form needs an `id` that is a UUID"))?;
    let file = form.file.expect("read_upload guarantees the file");
    let cmd = UploadFile {
        file_id: FileId::from_uuid(id),
        actor,
        name: FileName::new(&file.file_name)?,
        bytes: file.bytes,
    };
    state.app.commands.upload_file.handle(cmd).await?;
    // Relative to the API base, as the spec says.
    let location = format!("/files/{id}");
    Ok((StatusCode::CREATED, [(header::LOCATION, location)]).into_response())
}

async fn replace_file(
    State(state): State<HttpState>,
    AuthActor(actor): AuthActor,
    id: Result<Path<Uuid>, PathRejection>,
    multipart: Result<Multipart, MultipartRejection>,
) -> Result<StatusCode, ApiError> {
    let Path(id) = id.map_err(ApiError::invalid_request)?;
    let form = read_form(multipart, state.config.max_bytes).await?;
    let file = form.file.expect("read_upload guarantees the file");
    let cmd = ReplaceFile {
        file_id: FileId::from_uuid(id),
        actor,
        name: FileName::new(&file.file_name)?,
        bytes: file.bytes,
    };
    state.app.commands.replace_file.handle(cmd).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn list_files(
    State(state): State<HttpState>,
    AuthActor(actor): AuthActor,
) -> Result<Json<Vec<FileResponse>>, ApiError> {
    let files = state
        .app
        .queries
        .visible_files
        .handle(VisibleFiles { actor })
        .await?;
    Ok(Json(files.into_iter().map(to_wire).collect()))
}

async fn get_file(
    State(state): State<HttpState>,
    AuthActor(actor): AuthActor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<FileResponse>, ApiError> {
    let Path(id) = id.map_err(ApiError::invalid_request)?;
    let file = state
        .app
        .queries
        .file_by_id
        .handle(FileById {
            file_id: FileId::from_uuid(id),
            actor,
        })
        .await?;
    Ok(Json(to_wire(file)))
}

async fn delete_file(
    State(state): State<HttpState>,
    AuthActor(actor): AuthActor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<StatusCode, ApiError> {
    let Path(id) = id.map_err(ApiError::invalid_request)?;
    let cmd = DeleteFile {
        file_id: FileId::from_uuid(id),
        actor,
    };
    state.app.commands.delete_file.handle(cmd).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Signs links only for someone who may see the file (the query checks).
async fn file_links(
    State(state): State<HttpState>,
    AuthActor(actor): AuthActor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Response, ApiError> {
    let Path(id) = id.map_err(ApiError::invalid_request)?;
    let file = state
        .app
        .queries
        .file_by_id
        .handle(FileById {
            file_id: FileId::from_uuid(id),
            actor,
        })
        .await?;
    let config = &state.config;
    let expires = (config.now)() + config.link_lifetime.as_secs();
    let link = |disposition| {
        let claims = LinkClaims {
            file: id,
            actor,
            disposition,
        };
        let token = config.links.sign(&claims.encode(), expires);
        format!("{}/files/{id}/content/{token}", config.base_path)
    };
    let body = FileLinksResponse {
        download: link(Disposition::Attachment),
        view: files::can_show_inline(&file.content_type).then(|| link(Disposition::Inline)),
        expires_at: OffsetDateTime::from_unix_timestamp(i64::try_from(expires).unwrap_or(i64::MAX))
            .map_err(FileError::infra)?,
    };
    // A fresh signature on every call: never cache this answer either.
    Ok(([(header::CACHE_CONTROL, "private, no-store")], Json(body)).into_response())
}

/// No bearer token here: the signed link is the credential. It names the
/// person it was made for, and their access is checked again now.
async fn file_content(
    State(state): State<HttpState>,
    Path((id, token)): Path<(String, String)>,
) -> Response {
    let served = async {
        let claims = state
            .config
            .links
            .verify(&token, (state.config.now)())
            .map_err(|e| match e {
                LinkError::Expired => FileError::LinkExpired,
                LinkError::Invalid => FileError::NotFound,
            })?;
        let claims = LinkClaims::decode(&claims).ok_or(FileError::NotFound)?;
        // A link is for one file: the id in the path must be the signed one.
        if Uuid::parse_str(&id).ok() != Some(claims.file) {
            return Err(FileError::NotFound);
        }
        let found = state
            .app
            .queries
            .file_content
            .handle(FileContent {
                file_id: FileId::from_uuid(claims.file),
                actor: claims.actor,
            })
            .await?;
        Ok::<_, FileError>(files::file_response(
            found.bytes,
            &found.file.content_type,
            &found.file.name,
            claims.disposition,
        ))
    };
    match served.await {
        Ok(response) => response,
        Err(e) => {
            let mut response = ApiError::from(e).into_response();
            response
                .headers_mut()
                .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
            response
        }
    }
}

async fn read_form(
    multipart: Result<Multipart, MultipartRejection>,
    max_bytes: usize,
) -> Result<UploadForm, ApiError> {
    let mut multipart = multipart.map_err(ApiError::invalid_request)?;
    files::read_upload(&mut multipart, "file", max_bytes)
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
        previewable: files::can_show_inline(&file.content_type),
        name: file.name,
        content_type: file.content_type,
        size: file.size,
        owner_id: file.owner_id,
        uploaded_at: file.uploaded_at,
        updated_at: file.updated_at,
    }
}

// --- Errors: the ONE place a domain error becomes an HTTP status ----------

pub struct ApiError {
    status: StatusCode,
    body: ErrorBody,
}

impl ApiError {
    fn plain(status: StatusCode, slug: &str, message: &str) -> Self {
        Self {
            status,
            body: ErrorBody {
                slug: slug.to_owned(),
                message: message.to_owned(),
                params: BTreeMap::default(),
            },
        }
    }

    fn unauthenticated() -> Self {
        Self::plain(
            StatusCode::UNAUTHORIZED,
            "unauthenticated",
            "authentication required",
        )
    }

    /// Not multipart, a missing or malformed field, a path id that is not a UUID.
    fn invalid_request(rejection: impl std::fmt::Display) -> Self {
        tracing::debug!(%rejection, "invalid request");
        Self::plain(
            StatusCode::BAD_REQUEST,
            "invalid-request",
            "the request is malformed",
        )
    }
}

impl From<FileError> for ApiError {
    fn from(err: FileError) -> Self {
        let status = match err.kind() {
            ErrorKind::IncorrectInput => StatusCode::BAD_REQUEST,
            ErrorKind::TooLarge => StatusCode::PAYLOAD_TOO_LARGE,
            ErrorKind::NotFound => StatusCode::NOT_FOUND,
            ErrorKind::Forbidden => StatusCode::FORBIDDEN,
            ErrorKind::Conflict => StatusCode::CONFLICT,
            ErrorKind::Internal => {
                // The cause goes to the log, never to the client.
                tracing::error!(error = ?err, "request failed with an internal error");
                StatusCode::INTERNAL_SERVER_ERROR
            }
        };
        if err.kind() == ErrorKind::Internal {
            return Self::plain(status, err.slug(), "internal error");
        }
        Self {
            status,
            body: ErrorBody {
                slug: err.slug().to_owned(),
                message: err.to_string(),
                params: err
                    .params()
                    .into_iter()
                    .map(|(name, value)| (name.to_owned(), value.into()))
                    .collect(),
            },
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.status, Json(self.body)).into_response()
    }
}

// --- Middleware -----------------------------------------------------------

/// Take the caller's `x-request-id` or mint one, make it the correlation id
/// for everything this request causes (stored on outbox events, restored
/// when their handlers run), and echo it back.
async fn correlation_id(request: Request, next: Next) -> Response {
    let id = request
        .headers()
        .get("x-request-id")
        .and_then(|v| v.to_str().ok())
        .filter(|v| !v.is_empty() && v.len() <= 128)
        .map_or_else(|| Uuid::now_v7().to_string(), str::to_owned);

    let mut response = with_correlation_id(id.clone(), next.run(request)).await;
    if let Ok(value) = HeaderValue::from_str(&id) {
        response.headers_mut().insert("x-request-id", value);
    }
    response
}
