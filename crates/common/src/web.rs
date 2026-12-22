//! Serve the built frontend from inside the binary (hub common).
//!
//! The frontend is a single-page app compiled to static files (`web/dist`,
//! see the hub-frontend skill). The `service` crate embeds that folder and hands
//! it to [`attach`], which makes it the router's fallback:
//!
//! ```ignore
//! #[derive(rust_embed::RustEmbed)]
//! #[folder = "../../web/dist"] // relative to the service crate
//! struct WebAssets;
//!
//! let router = web::attach::<WebAssets>(router, WebConfig::default());
//! ```
//!
//! Rules it implements:
//! - A file that exists is served with its content type and an `ETag`.
//!   Files under `assets/` have a content hash in their name (Vite writes
//!   them), so they are cached forever; everything else is revalidated on
//!   every load, which is what makes a deploy visible at the next page load.
//! - A path that looks like a page (`/bookings/42`) answers `index.html`:
//!   the browser router takes it from there.
//! - A path that looks like a file but does not exist, anything under a
//!   reserved API prefix, and every non-GET request answer `404` in the
//!   hub's error document. Never `index.html`: HTML answered for a missing
//!   script is cached and executed as a broken script.
//! - Every response carries a Content-Security-Policy that allows only this
//!   origin. The frontend keeps its refresh token in `localStorage`, so a
//!   script injected into the page could steal it; this header is what stops
//!   an injected script from running or sending data elsewhere.
//!
//! With no `index.html` embedded (the frontend was not built), the service
//! works as an API only and says so in the log at `warn`.
use std::{fmt::Write as _, sync::Arc};

use axum::{
    Router,
    body::Body,
    extract::State,
    http::{HeaderMap, HeaderValue, Method, StatusCode, Uri, header},
    response::{IntoResponse, Response},
};
use rust_embed::RustEmbed;
use tower_http::compression::CompressionLayer;

use crate::error::ApiError;

const INDEX: &str = "index.html";
/// Vite puts every file whose name contains a content hash here.
const HASHED_DIR: &str = "assets/";

/// What the fallback needs to know about the rest of the router.
#[derive(Debug, Clone)]
pub struct WebConfig {
    reserved: Vec<String>,
    csp: Vec<(String, Vec<String>)>,
}

impl Default for WebConfig {
    fn default() -> Self {
        let own = |sources: &[&str]| sources.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        Self {
            reserved: own(&["/api", "/oauth", "/health", "/healthz", "/metrics"]),
            csp: vec![
                ("default-src".into(), own(&["'self'"])),
                ("script-src".into(), own(&["'self'"])),
                ("style-src".into(), own(&["'self'"])),
                ("img-src".into(), own(&["'self'", "data:"])),
                ("font-src".into(), own(&["'self'"])),
                ("connect-src".into(), own(&["'self'"])),
                ("object-src".into(), own(&["'none'"])),
                ("base-uri".into(), own(&["'self'"])),
                ("form-action".into(), own(&["'self'"])),
                ("frame-ancestors".into(), own(&["'none'"])),
            ],
        }
    }
}

impl WebConfig {
    /// Another path prefix that belongs to the server, not to the frontend:
    /// an unknown path under it answers a JSON:API 404 instead of the app.
    #[must_use]
    pub fn reserve(mut self, prefix: &str) -> Self {
        self.reserved.push(prefix.trim_end_matches('/').to_owned());
        self
    }

    /// Allow one more source in one CSP directive, e.g. the file-storage
    /// host for downloads: `allow("img-src", "https://files.example.org")`.
    /// Every addition widens what an injected script could reach, so add
    /// exact origins, never `*` and never `'unsafe-inline'` for scripts.
    #[must_use]
    pub fn allow(mut self, directive: &str, source: &str) -> Self {
        match self.csp.iter_mut().find(|(name, _)| name == directive) {
            Some((_, sources)) => sources.push(source.to_owned()),
            None => self
                .csp
                .push((directive.to_owned(), vec![source.to_owned()])),
        }
        self
    }

    pub fn content_security_policy(&self) -> String {
        let directives: Vec<String> = self
            .csp
            .iter()
            .map(|(name, sources)| format!("{name} {}", sources.join(" ")))
            .collect();
        directives.join("; ")
    }

    /// However it was written: `/%61pi` is `/api`.
    fn is_reserved(&self, path: &str) -> bool {
        let path = percent_decoded(path);
        self.reserved.iter().any(|prefix| {
            path.strip_prefix(prefix.as_str())
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
        })
    }
}

struct WebState {
    config: WebConfig,
    csp: HeaderValue,
}

/// Was a frontend embedded at build time?
pub fn is_built<E: RustEmbed>() -> bool {
    E::get(INDEX).is_some()
}

/// Make the embedded frontend the fallback of `router`. Call it after every
/// route is merged and BEFORE `telemetry::http_layer`, and keep the rate
/// limit on the API routers only: one page load is a dozen file requests.
pub fn attach<E: RustEmbed + 'static>(router: Router, config: WebConfig) -> Router {
    if !is_built::<E>() {
        tracing::warn!(
            "no frontend embedded (web/dist had no index.html at build time); serving the API only"
        );
    }
    let csp = HeaderValue::from_str(&config.content_security_policy())
        .expect("CSP sources are plain ASCII");
    let web = Router::new()
        .fallback(serve::<E>)
        .with_state(Arc::new(WebState { config, csp }))
        .layer(CompressionLayer::new());
    router.fallback_service(web)
}

async fn serve<E: RustEmbed>(
    State(state): State<Arc<WebState>>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
) -> Response {
    let path = uri.path();
    if !(method == Method::GET || method == Method::HEAD) || state.config.is_reserved(path) {
        return not_found();
    }
    let file = path.trim_start_matches('/');
    let (name, asset) = match E::get(file) {
        Some(asset) if !file.is_empty() => (file, asset),
        // No such file. A last segment with a dot was meant to be a file
        // (`/favicon.ico`, `/assets/app-1a2b.js`); anything else is a page
        // of the single-page app.
        _ if looks_like_a_file(file) => return not_found(),
        _ => match E::get(INDEX) {
            Some(index) => (INDEX, index),
            None => return not_found(),
        },
    };

    let etag = format!("\"{}\"", hex(&asset.metadata.sha256_hash()[..16]));
    let cache = if name.starts_with(HASHED_DIR) {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };
    let unchanged = headers
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|sent| sent.split(',').any(|tag| tag.trim() == etag));

    let mut response = if unchanged {
        StatusCode::NOT_MODIFIED.into_response()
    } else {
        let mut response = Response::new(Body::from(asset.data));
        let mime = asset.metadata.mimetype();
        let content_type = match mime {
            "text/html" | "text/css" | "text/javascript" | "application/javascript" => {
                format!("{mime}; charset=utf-8")
            }
            other => other.to_owned(),
        };
        if let Ok(value) = HeaderValue::from_str(&content_type) {
            response.headers_mut().insert(header::CONTENT_TYPE, value);
        }
        response
    };
    let h = response.headers_mut();
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
    if let Ok(value) = HeaderValue::from_str(&etag) {
        h.insert(header::ETAG, value);
    }
    h.insert(header::CONTENT_SECURITY_POLICY, state.csp.clone());
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    h.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("same-origin"),
    );
    h.insert(
        "cross-origin-opener-policy",
        HeaderValue::from_static("same-origin"),
    );
    response
}

fn looks_like_a_file(path: &str) -> bool {
    path.starts_with(HASHED_DIR)
        || path
            .rsplit('/')
            .next()
            .is_some_and(|last| last.contains('.'))
}

/// For a comparison only: what is not a valid escape stays as it is.
fn percent_decoded(path: &str) -> String {
    let digit = |byte: Option<&u8>| char::from(*byte?).to_digit(16);
    let (bytes, mut decoded, mut at) = (path.as_bytes(), Vec::new(), 0);
    while let Some(byte) = bytes.get(at) {
        let escaped = match (byte, digit(bytes.get(at + 1)), digit(bytes.get(at + 2))) {
            (b'%', Some(high), Some(low)) => u8::try_from(high * 16 + low).ok(),
            _ => None,
        };
        decoded.push(escaped.unwrap_or(*byte));
        at += if escaped.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

fn not_found() -> Response {
    ApiError::plain(StatusCode::NOT_FOUND, "not-found", "no such route").into_response()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut hex, b| {
        let _ = write!(hex, "{b:02x}");
        hex
    })
}

/// Middleware: take the caller's `x-request-id` or mint one, make it the
/// correlation id for everything this request causes (stored on outbox
/// events, restored when their handlers run), and echo it back. Layer it on
/// every API router: `.layer(axum::middleware::from_fn(correlation_id))`.
pub async fn correlation_id(
    request: axum::extract::Request,
    next: axum::middleware::Next,
) -> Response {
    let id = request
        .headers()
        .get("x-request-id")
        .and_then(|v| v.to_str().ok())
        .filter(|v| !v.is_empty() && v.len() <= 128)
        .map_or_else(|| uuid::Uuid::now_v7().to_string(), str::to_owned);

    let mut response = crate::messaging::with_correlation_id(id.clone(), next.run(request)).await;
    if let Ok(value) = HeaderValue::from_str(&id) {
        response.headers_mut().insert("x-request-id", value);
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reserved_address_is_reserved_however_it_is_written() {
        let config = WebConfig::default().reserve("/webhooks/");
        for path in [
            "/api",
            "/api/",
            "/%61pi/x",
            "/a%70%69",
            "/%77ebhooks",
            "/api%2Fx",
        ] {
            assert!(config.is_reserved(path), "{path}");
        }
        for path in [
            "/", "/apis", "/%61pis", "/app/api", "/%", "/%6", "/%zzapi", "/%FF",
        ] {
            assert!(!config.is_reserved(path), "{path}");
        }
    }
}
