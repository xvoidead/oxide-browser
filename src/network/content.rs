use super::{Body, Error, Kind};
use crate::{Url, document::Document, dom::Dom};
use encoding_rs::{Encoding, UTF_8, UTF_16BE, UTF_16LE};
use mime::Mime;
use std::sync::Arc;

/// Encoded raster data, ready for a separate, size-limited pixel decoder.
pub struct Image {
    pub url: Url,
    pub media_type: String,
    pub bytes: Arc<[u8]>,
}

impl Image {
    pub(super) fn new(url: Url, body: Body) -> Self {
        Self {
            url,
            media_type: body.mime.essence_str().to_owned(),
            bytes: body.bytes,
        }
    }
}

pub(super) fn check_type(kind: Kind, mime: &Mime) -> Result<(), Error> {
    match (kind, mime.essence_str()) {
        (Kind::Page, "text/html")
        | (Kind::Stylesheet, "text/css")
        | (Kind::Image, "image/png" | "image/jpeg" | "image/gif" | "image/webp") => Ok(()),
        _ => Err(Error::MediaType),
    }
}

pub(super) fn check_image(mime: &Mime, bytes: &[u8]) -> Result<(), Error> {
    let matches = match mime.essence_str() {
        "image/png" => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        "image/jpeg" => bytes.starts_with(b"\xff\xd8\xff"),
        "image/gif" => bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a"),
        "image/webp" => bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP"),
        _ => false,
    };
    if matches {
        Ok(())
    } else {
        Err(Error::InvalidImage)
    }
}

fn meta_encoding(bytes: &[u8]) -> Option<&'static Encoding> {
    let head = &bytes[..bytes.len().min(1024)];
    if !head.windows(5).any(|s| s.eq_ignore_ascii_case(b"<meta")) {
        return None;
    }
    let dom = Dom::parse(&String::from_utf8_lossy(head));
    for meta in dom.elements().filter(|e| e.html_name() == Some("meta")) {
        let encoding = if let Some(label) = meta.attr("charset") {
            Encoding::for_label_no_replacement(label.as_bytes())
        } else if meta
            .attr("http-equiv")
            .is_some_and(|s| s.eq_ignore_ascii_case("content-type"))
        {
            meta.attr("content")
                .and_then(|s| s.parse::<Mime>().ok())
                .and_then(|m| charset(&m))
        } else {
            None
        };
        if let Some(enc) = encoding {
            return Some(if enc == UTF_16LE || enc == UTF_16BE {
                UTF_8
            } else {
                enc
            });
        }
    }
    None
}

fn charset(mime: &Mime) -> Option<&'static Encoding> {
    Encoding::for_label_no_replacement(mime.get_param(mime::CHARSET)?.as_str().as_bytes())
}

pub(super) fn document(url: Url, body: Body, limit: usize) -> Result<Document, Error> {
    let bytes = &body.bytes;
    let (encoding, skip) = Encoding::for_bom(bytes).unwrap_or_else(|| {
        (
            charset(&body.mime)
                .or_else(|| meta_encoding(bytes))
                .unwrap_or(UTF_8),
            0,
        )
    });
    let (text, _) = encoding.decode_without_bom_handling(&bytes[skip..]);
    if text.len() > limit {
        return Err(Error::TooLarge);
    }
    Document::parse(url, &text).map_err(Error::Navigation)
}
