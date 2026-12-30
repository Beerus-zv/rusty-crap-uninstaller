//! Port of `Klocman.Extensions.XmlExtensions` (`C# XmlExtensions.cs`).
//!
//! The C# side works on `System.Xml.Linq.XElement` + `XmlSerializer`.
//! Here XML fragments are represented as plain strings; `get_or_create_element`
//! inserts an empty child element when no direct child with that name exists.

/// Return the inner XML of the first direct child `<name>...</name>`.
fn find_child<'a>(base: &'a str, name: &str) -> Option<(usize, usize)> {
    let open = format!("<{name}");
    let close = format!("</{name}>");
    let mut search_from = 0;
    while let Some(pos) = base[search_from..].find(&open) {
        let abs = search_from + pos;
        let after = abs + open.len();
        // Must be followed by '>' or whitespace then '>'.
        let bytes = base.as_bytes();
        if after >= bytes.len() {
            return None;
        }
        let c = bytes[after];
        if c != b'>' && !c.is_ascii_whitespace() && c != b'/' {
            search_from = abs + 1;
            continue;
        }
        // Find end of opening tag.
        let open_end = match base[after..].find('>') {
            Some(p) => after + p,
            None => return None,
        };
        if base[after..open_end].ends_with('/') {
            return Some((abs, open_end + 1));
        }
        if let Some(rel_close) = base[open_end + 1..].find(&close) {
            let close_pos = open_end + 1 + rel_close;
            return Some((abs, close_pos + close.len()));
        }
        return Some((abs, open_end + 1));
    }
    None
}

/// Get element with supplied name; if none exists, insert an empty one.
pub fn get_or_create_element(base: &str, name: &str) -> (String, String) {
    if let Some((start, end)) = find_child(base, name) {
        // Return the element itself (opening through closing tag) and full base.
        let element = base[start..end].to_string();
        if element.ends_with("/>") {
            return (base.to_string(), element);
        }
        return (base.to_string(), element);
    }
    let empty = format!("<{name} />");
    // Insert before the final closing tag of the base element.
    let updated = if let Some(last_lt) = base.rfind("</") {
        let mut s = String::with_capacity(base.len() + empty.len());
        s.push_str(&base[..last_lt]);
        s.push_str(&empty);
        s.push_str(&base[last_lt..]);
        s
    } else {
        let mut s = String::with_capacity(base.len() + empty.len());
        s.push_str(base);
        s.push_str(&empty);
        s
    };
    (updated, empty)
}

/// Serialize a simple value as a string. C# `XmlSerializer.Serialize` with
/// `UnicodeEncoding(false,false)` and `OmitXmlDeclaration = true`; for
/// string values this is the escaped text. `null` returns `None`.
pub fn serialize_xml_string(value: Option<&str>, indent: bool) -> Option<String> {
    let v = value?;
    let escaped = v
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    if indent {
        Some(escaped)
    } else {
        Some(escaped)
    }
}

/// Deserialize a simple XML string. `null` or empty returns `None`, matching
/// the C# early return.
pub fn deserialize_xml_string(xml: Option<&str>) -> Option<Result<String, String>> {
    let xml = xml?;
    if xml.is_empty() {
        return None;
    }
    Some(unescape(xml))
}

fn unescape(s: &str) -> Result<String, String> {
    Ok(s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn get_or_create_existing() {
        let (updated, el) = get_or_create_element("<root><a>1</a></root>", "a");
        assert_eq!(updated, "<root><a>1</a></root>");
        assert_eq!(el, "<a>1</a>");
    }

    #[test]
    fn get_or_create_missing() {
        let (updated, el) = get_or_create_element("<root><a>1</a></root>", "b");
        assert_eq!(updated, "<root><a>1</a><b /></root>");
        assert_eq!(el, "<b />");
    }
}
