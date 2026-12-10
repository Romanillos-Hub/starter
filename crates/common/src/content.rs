//! What uploaded bytes are, decided from the bytes themselves (never from
//! the name or the type a client claims). Pure: the app layer uses it.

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
