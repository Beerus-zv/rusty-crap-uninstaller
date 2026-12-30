//! Port of `Klocman.Extensions.WebExtensions` (C# `WebExtensions.cs`).

use encoding_rs::Encoding;

/// Parse the charset from a `Content-Type` header value.
/// Returns `None` when no charset is present or it is empty.
/// Mirrors `GetEncodingFrom`; an unknown charset yields `Err` with the same
/// message shape as the C# `InvalidOperationException`.
pub fn encoding_from_content_type(content_type: Option<&str>) -> Result<Option<&'static Encoding>, String> {
    let Some(content_type) = content_type else {
        return Ok(None);
    };
    let parts: Vec<&str> = content_type.split(';').collect();
    if parts.len() <= 1 {
        return Ok(None);
    }
    let charset_part = parts.iter().skip(1).find(|p| {
        p.trim_start()
            .to_lowercase()
            .starts_with("charset")
    });
    let Some(charset_part) = charset_part else {
        return Ok(None);
    };
    let charset_parts: Vec<&str> = charset_part.split('=').collect();
    if charset_parts.len() != 2 {
        return Ok(None);
    }
    let charset_name = charset_parts[1].trim();
    if charset_name.is_empty() {
        return Ok(None);
    }
    match Encoding::for_label(charset_name.as_bytes()) {
        Some(enc) => Ok(Some(enc)),
        None => Err(format!(
            "The server returned data in an unknown encoding: {charset_name}"
        )),
    }
}

/// Decode raw bytes using the charset from `Content-Type`, defaulting to UTF-8.
pub fn decode_aware_of_encoding(raw: &[u8], content_type: Option<&str>) -> Result<String, String> {
    let enc = encoding_from_content_type(content_type)?.unwrap_or(encoding_rs::UTF_8);
    let (cow, _, _) = enc.decode(raw);
    Ok(cow.into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn charset_parsing() {
        let e = encoding_from_content_type(Some("text/html; charset=utf-8")).unwrap();
        assert_eq!(e.unwrap().name(), "UTF-8");
        let e = encoding_from_content_type(Some("text/html; charset=windows-1251")).unwrap();
        assert_eq!(e.unwrap().name(), "windows-1251");
        assert!(encoding_from_content_type(Some("text/html")).unwrap().is_none());
        assert!(encoding_from_content_type(None).unwrap().is_none());
        assert!(
            encoding_from_content_type(Some("text/html; charset="))
                .unwrap()
                .is_none()
        );
        assert!(encoding_from_content_type(Some("text/html; charset=nope-enc-xyz")).is_err());
    }

    #[test]
    fn decodes_windows_1251() {
        // "Привет" in windows-1251
        let bytes = [0xCF, 0xF0, 0xE8, 0xE2, 0xE5, 0xF2];
        let s = decode_aware_of_encoding(&bytes, Some("text/plain; charset=windows-1251")).unwrap();
        assert_eq!(s, "Привет");
    }
}
