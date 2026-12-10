//! Uploading and serving people's files over HTTP (hub common): the pieces
//! every context that owns files needs around `storage`.
//!
//!   `read_upload`    - a multipart form with one file, read with a size cap
//!                    that stops reading as soon as it is passed
//!   `sniff`          - the content type, decided from the bytes; what the
//!                    client says is never trusted
//!   `LinkSigner`     - short-lived signed links (HMAC-SHA256), so an `<img>`
//!                    or a plain link can fetch a file without a bearer token
//!   `file_response`  - the bytes with the headers that make serving them safe
//!
//! The owning context still decides who may see a file (its repository
//! checks the `Actor` before a link is signed and again when it is used),
//! records the facts (name, type, size, owner) in its database, and builds
//! the object key from ids it generated. See hub-backend
//! `references/storage-and-email.md`, "Files people upload".
use std::fmt::Write as _;

use axum::{
    body::Body,
    extract::Multipart,
    http::{HeaderValue, header},
    response::{IntoResponse, Response},
};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use bytes::{Bytes, BytesMut};
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;

/// The hub default for one upload: documents and photos, not video.
pub const DEFAULT_MAX_UPLOAD_BYTES: usize = 10 * 1024 * 1024;

/// How many bytes of text fields (an id, a title) a form may carry next to
/// the file. Anything longer is not a field, it is an attack or a mistake.
const MAX_FIELD_BYTES: usize = 4 * 1024;

// --- Reading an upload ------------------------------------------------------

/// The file part of a form.
#[derive(Debug, Clone)]
pub struct UploadedFile {
    /// As the browser sent it: untrusted, may hold a path or anything else.
    /// The owning context turns it into its own value object.
    pub file_name: String,
    pub bytes: Bytes,
}

/// A multipart form: one file, and small text fields next to it.
#[derive(Debug, Default)]
pub struct UploadForm {
    pub file: Option<UploadedFile>,
    pub fields: Vec<(String, String)>,
}

impl UploadForm {
    pub fn field(&self, name: &str) -> Option<&str> {
        self.fields
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum UploadError {
    #[error("the file is larger than {max} bytes")]
    TooLarge { max: usize },
    #[error("the form has no file part named {0:?}")]
    MissingFile(&'static str),
    #[error("the file is empty")]
    Empty,
    #[error("the form is not valid multipart")]
    Malformed,
}

/// Read a `multipart/form-data` body whose file part is called
/// `file_field`. The file is read chunk by chunk and the read stops as soon
/// as it passes `max_bytes`, so an oversized upload costs at most
/// `max_bytes` of memory. A second file part, or a text field over 4 KiB,
/// is `Malformed`.
///
/// Raise axum's body limit on the route to a little over `max_bytes`
/// (`DefaultBodyLimit::max(max_bytes + 64 * 1024)`); its default (2 MiB)
/// would otherwise answer first, without the hub error shape.
pub async fn read_upload(
    multipart: &mut Multipart,
    file_field: &'static str,
    max_bytes: usize,
) -> Result<UploadForm, UploadError> {
    let mut form = UploadForm::default();
    while let Some(mut part) = multipart
        .next_field()
        .await
        .map_err(|e| multipart_error(&e, max_bytes))?
    {
        let name = part.name().unwrap_or_default().to_owned();
        if name == file_field {
            if form.file.is_some() {
                return Err(UploadError::Malformed);
            }
            let file_name = part.file_name().unwrap_or_default().to_owned();
            let mut bytes = BytesMut::new();
            while let Some(chunk) = part
                .chunk()
                .await
                .map_err(|e| multipart_error(&e, max_bytes))?
            {
                if bytes.len() + chunk.len() > max_bytes {
                    return Err(UploadError::TooLarge { max: max_bytes });
                }
                bytes.extend_from_slice(&chunk);
            }
            if bytes.is_empty() {
                return Err(UploadError::Empty);
            }
            form.file = Some(UploadedFile {
                file_name,
                bytes: bytes.freeze(),
            });
        } else {
            let mut value = BytesMut::new();
            while let Some(chunk) = part
                .chunk()
                .await
                .map_err(|e| multipart_error(&e, max_bytes))?
            {
                if value.len() + chunk.len() > MAX_FIELD_BYTES {
                    return Err(UploadError::Malformed);
                }
                value.extend_from_slice(&chunk);
            }
            let value = String::from_utf8(value.to_vec()).map_err(|_| UploadError::Malformed)?;
            form.fields.push((name, value));
        }
    }
    if form.file.is_none() {
        return Err(UploadError::MissingFile(file_field));
    }
    Ok(form)
}

/// axum's own body limit surfaces as a multipart error; it means the same
/// thing as ours.
fn multipart_error(e: &axum::extract::multipart::MultipartError, max: usize) -> UploadError {
    if e.status() == axum::http::StatusCode::PAYLOAD_TOO_LARGE {
        tracing::debug!(error = %e, "upload over the body limit");
        UploadError::TooLarge { max }
    } else {
        tracing::debug!(error = %e, "malformed multipart body");
        UploadError::Malformed
    }
}

// --- What the bytes are -----------------------------------------------------

pub const OCTET_STREAM: &str = "application/octet-stream";
pub const TEXT_PLAIN: &str = "text/plain; charset=utf-8";

/// The content type of `bytes`, from their first bytes (magic numbers),
/// for the formats a browser can show safely; `text/plain` for valid UTF-8
/// with no control characters other than whitespace; otherwise
/// `application/octet-stream`. The client's `Content-Type` and the file
/// name's extension are never consulted: both are whatever the client
/// wants them to be.
///
/// Deliberately absent: SVG and HTML (they run scripts when opened), and
/// every format a browser would hand to a plugin.
pub fn sniff(bytes: &[u8]) -> &'static str {
    const SIGNATURES: &[(&[u8], &str)] = &[
        (b"\x89PNG\r\n\x1a\n", "image/png"),
        (b"\xff\xd8\xff", "image/jpeg"),
        (b"GIF87a", "image/gif"),
        (b"GIF89a", "image/gif"),
        (b"%PDF-", "application/pdf"),
    ];
    if let Some((_, mime)) = SIGNATURES
        .iter()
        .find(|(magic, _)| bytes.starts_with(magic))
    {
        return mime;
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return "image/webp";
    }
    if looks_like_text(bytes) {
        return TEXT_PLAIN;
    }
    OCTET_STREAM
}

fn looks_like_text(bytes: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return false;
    };
    // A leading `<` might be HTML or SVG that a lenient browser would
    // render; it stays an octet stream, downloaded, never shown.
    !text.trim_start().starts_with('<')
        && text
            .chars()
            .all(|c| !c.is_control() || matches!(c, '\n' | '\r' | '\t' | '\u{feff}'))
}

/// May a browser be told to show this type itself (`Content-Disposition:
/// inline`)? Only what `sniff` recognises: images, PDF, plain text.
pub fn can_show_inline(content_type: &str) -> bool {
    matches!(
        content_type,
        "image/png" | "image/jpeg" | "image/gif" | "image/webp" | "application/pdf" | TEXT_PLAIN
    )
}

// --- Signed links -------------------------------------------------------------

/// Signs short-lived links. A link is `<expires>.<claims>.<signature>`,
/// URL-safe, meant to be a PATH segment (`/api/files/{id}/content/{token}`):
/// a CDN that ignores query strings in its cache key can then never serve
/// one person's file for another's link. The claims are a string the
/// caller composes and reads back (which file, for whom, inline or not).
///
/// A link is a bearer credential until it expires: keep lifetimes in
/// minutes, and re-check access when it is used, so a deleted file or a
/// removed permission ends it at once.
#[derive(Clone)]
pub struct LinkSigner {
    key: [u8; 32],
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum LinkError {
    #[error("the link has expired")]
    Expired,
    #[error("the link is not valid")]
    Invalid,
}

impl LinkSigner {
    /// Derive the key from secret material the service already keeps (the
    /// token-signing key), separated by `purpose`, so no new secret has to
    /// be configured and the derived key reveals nothing about the source.
    pub fn derive(secret: &[u8], purpose: &str) -> Self {
        let mut mac =
            <Hmac<Sha256> as KeyInit>::new_from_slice(secret).expect("HMAC takes any key length");
        mac.update(b"hub link signer v1\0");
        mac.update(purpose.as_bytes());
        Self {
            key: mac.finalize().into_bytes().into(),
        }
    }

    fn mac(&self, expires: u64, claims: &str) -> Hmac<Sha256> {
        let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(&self.key)
            .expect("HMAC takes any key length");
        mac.update(&expires.to_be_bytes());
        mac.update(claims.as_bytes());
        mac
    }

    /// `expires`: Unix seconds.
    pub fn sign(&self, claims: &str, expires: u64) -> String {
        let signature = self.mac(expires, claims).finalize().into_bytes();
        format!(
            "{expires}.{}.{}",
            URL_SAFE_NO_PAD.encode(claims),
            URL_SAFE_NO_PAD.encode(signature)
        )
    }

    /// The claims of a valid, unexpired link. The signature is checked in
    /// constant time and before the expiry, so a forged link learns nothing.
    pub fn verify(&self, token: &str, now: u64) -> Result<String, LinkError> {
        let mut parts = token.splitn(3, '.');
        let (Some(expires), Some(claims), Some(signature)) =
            (parts.next(), parts.next(), parts.next())
        else {
            return Err(LinkError::Invalid);
        };
        let expires: u64 = expires.parse().map_err(|_| LinkError::Invalid)?;
        let claims = URL_SAFE_NO_PAD
            .decode(claims)
            .ok()
            .and_then(|c| String::from_utf8(c).ok())
            .ok_or(LinkError::Invalid)?;
        let signature = URL_SAFE_NO_PAD
            .decode(signature)
            .map_err(|_| LinkError::Invalid)?;
        self.mac(expires, &claims)
            .verify_slice(&signature)
            .map_err(|_| LinkError::Invalid)?;
        if now >= expires {
            return Err(LinkError::Expired);
        }
        Ok(claims)
    }
}

// --- Serving the bytes ---------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Disposition {
    /// Shown by the browser, for `can_show_inline` types only.
    Inline,
    /// Saved as a file.
    Attachment,
}

/// A response that serves `bytes` as a file, safely:
///
/// - `Content-Type` is what the server sniffed, and `nosniff` stops the
///   browser from guessing something else (an "image" that is HTML).
/// - `inline` only for `can_show_inline` types; anything else is an
///   attachment whatever was asked.
/// - Its own Content-Security-Policy: no scripts, no requests, a sandbox
///   (except for PDF, whose viewer a sandbox disables; a PDF cannot reach
///   the page's storage either way), and no framing by other sites.
/// - `Cache-Control: private, no-store`: the URL is a credential, and no
///   shared cache (a CDN) may keep the answer for anybody else.
/// - `Referrer-Policy: no-referrer`, so a link followed from inside the file
///   does not carry the signed URL away, and `Cross-Origin-Resource-Policy:
///   same-origin`, so other sites cannot embed it.
pub fn file_response(
    bytes: Bytes,
    content_type: &str,
    file_name: &str,
    disposition: Disposition,
) -> Response {
    let inline = disposition == Disposition::Inline && can_show_inline(content_type);
    let csp = if content_type == "application/pdf" && inline {
        "default-src 'none'; frame-ancestors 'self'"
    } else {
        "default-src 'none'; img-src 'self'; style-src 'unsafe-inline'; frame-ancestors 'self'; sandbox"
    };
    let content_type = if can_show_inline(content_type) {
        content_type
    } else {
        OCTET_STREAM
    };
    let mut response = Response::new(Body::from(bytes));
    let h = response.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(content_type).unwrap_or(HeaderValue::from_static(OCTET_STREAM)),
    );
    if let Ok(value) = HeaderValue::from_str(&content_disposition(inline, file_name)) {
        h.insert(header::CONTENT_DISPOSITION, value);
    }
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    h.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, no-store"),
    );
    h.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(csp),
    );
    h.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    h.insert(
        "cross-origin-resource-policy",
        HeaderValue::from_static("same-origin"),
    );
    response.into_response()
}

/// RFC 6266: an ASCII `filename` for old clients (anything else becomes
/// `_`) and the real name as UTF-8 in `filename*`. Quotes, backslashes,
/// control characters and path separators never reach the header.
pub fn content_disposition(inline: bool, file_name: &str) -> String {
    let kind = if inline { "inline" } else { "attachment" };
    let name: String = file_name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or_default()
        .chars()
        .filter(|c| !c.is_control())
        .collect();
    let name = if name.trim().is_empty() {
        "file".to_owned()
    } else {
        name
    };
    let ascii: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_graphic() && c != '"' && c != '\\' || c == ' ' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let mut encoded = String::new();
    for b in name.bytes() {
        if b.is_ascii_alphanumeric() || b"!#$&+-.^_`|~".contains(&b) {
            encoded.push(char::from(b));
        } else {
            let _ = write!(encoded, "%{b:02X}");
        }
    }
    format!("{kind}; filename=\"{ascii}\"; filename*=UTF-8''{encoded}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sniff_trusts_the_bytes_only() {
        assert_eq!(sniff(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR"), "image/png");
        assert_eq!(sniff(b"\xff\xd8\xff\xe0\0\x10JFIF"), "image/jpeg");
        assert_eq!(sniff(b"GIF89a...."), "image/gif");
        assert_eq!(sniff(b"RIFF\x24\0\0\0WEBPVP8 "), "image/webp");
        assert_eq!(sniff(b"%PDF-1.7\n"), "application/pdf");
        assert_eq!(sniff("Hola, ¿qué tal?\r\n\tAdiós".as_bytes()), TEXT_PLAIN);
        // Things a browser would run, or that are not text, are not shown.
        assert_eq!(sniff(b"<svg onload=alert(1)>"), OCTET_STREAM);
        assert_eq!(sniff(b"  <!doctype html><script>"), OCTET_STREAM);
        assert_eq!(sniff(b"text with a \0 NUL"), OCTET_STREAM);
        assert_eq!(sniff(b"\xc3\x28 invalid utf-8"), OCTET_STREAM);
        assert_eq!(sniff(b"PK\x03\x04 a zip"), OCTET_STREAM);
    }

    #[test]
    fn only_sniffed_safe_types_are_shown_inline() {
        for ok in [
            "image/png",
            "image/jpeg",
            "image/gif",
            "image/webp",
            "application/pdf",
            TEXT_PLAIN,
        ] {
            assert!(can_show_inline(ok), "{ok}");
        }
        for no in [
            "image/svg+xml",
            "text/html",
            "text/plain",
            OCTET_STREAM,
            "application/javascript",
        ] {
            assert!(!can_show_inline(no), "{no}");
        }
    }

    #[test]
    fn links_verify_until_they_expire_and_never_when_touched() {
        let signer = LinkSigner::derive(b"the token signing key", "files");
        let token = signer.sign("file=1;user=2", 1_000);
        assert!(
            token
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b)),
            "fits in a path segment: {token}"
        );
        assert_eq!(signer.verify(&token, 999).unwrap(), "file=1;user=2");
        assert_eq!(signer.verify(&token, 1_000), Err(LinkError::Expired));

        // Another purpose or another secret: another key.
        assert_eq!(
            LinkSigner::derive(b"the token signing key", "avatars").verify(&token, 0),
            Err(LinkError::Invalid)
        );
        assert_eq!(
            LinkSigner::derive(b"another key", "files").verify(&token, 0),
            Err(LinkError::Invalid)
        );

        // Changing the expiry, the claims or the signature breaks it.
        let (_, rest) = token.split_once('.').unwrap();
        assert_eq!(
            signer.verify(&format!("9999.{rest}"), 0),
            Err(LinkError::Invalid)
        );
        let forged = signer.sign("file=1;user=3", 1_000);
        let (head, _) = token.rsplit_once('.').unwrap();
        let (_, forged_sig) = forged.rsplit_once('.').unwrap();
        assert_eq!(
            signer.verify(&format!("{head}.{forged_sig}"), 0),
            Err(LinkError::Invalid)
        );
        for junk in ["", "1", "1.2", "x.y.z", "1.@@.##"] {
            assert_eq!(signer.verify(junk, 0), Err(LinkError::Invalid), "{junk}");
        }
    }

    #[test]
    fn content_disposition_keeps_the_name_and_nothing_dangerous() {
        assert_eq!(
            content_disposition(false, "informe final.pdf"),
            "attachment; filename=\"informe final.pdf\"; filename*=UTF-8''informe%20final.pdf"
        );
        assert_eq!(
            content_disposition(true, "año\"2026\".txt"),
            "inline; filename=\"a_o_2026_.txt\"; filename*=UTF-8''a%C3%B1o%222026%22.txt"
        );
        let header = content_disposition(false, "../../etc/pass\r\nwd");
        assert!(
            header.starts_with("attachment; filename=\"passwd\""),
            "{header}"
        );
        assert_eq!(
            content_disposition(false, ""),
            "attachment; filename=\"file\"; filename*=UTF-8''file"
        );
    }

    #[test]
    fn a_file_is_served_with_the_safe_headers() {
        let r = file_response(
            Bytes::from_static(b"<p>"),
            "text/html",
            "x.html",
            Disposition::Inline,
        );
        let h = r.headers();
        assert_eq!(
            h["content-type"], OCTET_STREAM,
            "unknown types are never labelled as such"
        );
        assert!(
            h["content-disposition"]
                .to_str()
                .unwrap()
                .starts_with("attachment;")
        );
        assert_eq!(h["x-content-type-options"], "nosniff");
        assert_eq!(h["cache-control"], "private, no-store");
        assert!(
            h["content-security-policy"]
                .to_str()
                .unwrap()
                .ends_with("sandbox")
        );
        assert_eq!(h["referrer-policy"], "no-referrer");

        let r = file_response(
            Bytes::from_static(b"%PDF-"),
            "application/pdf",
            "a.pdf",
            Disposition::Inline,
        );
        assert!(
            r.headers()["content-disposition"]
                .to_str()
                .unwrap()
                .starts_with("inline;")
        );
        assert!(
            !r.headers()["content-security-policy"]
                .to_str()
                .unwrap()
                .contains("sandbox")
        );

        let r = file_response(
            Bytes::from_static(b"hola"),
            TEXT_PLAIN,
            "a.txt",
            Disposition::Attachment,
        );
        assert_eq!(r.headers()["content-type"], TEXT_PLAIN);
        assert!(
            r.headers()["content-disposition"]
                .to_str()
                .unwrap()
                .starts_with("attachment;")
        );
    }
}
