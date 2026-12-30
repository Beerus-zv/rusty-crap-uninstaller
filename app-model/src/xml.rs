//! Minimal XML text helpers shared by the serializers that must reproduce
//! `.NET` `XmlSerializer` output byte for byte.

/// Escape element text the way `XmlTextWriter.WriteString` does: `&`, `<`, `>`
/// are escaped, quotes are left alone; CR in text is escaped as `&#xD;` so it
/// survives a round trip.
pub(crate) fn escape_text(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 8);
    for c in input.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\r' => out.push_str("&#xD;"),
            _ => out.push(c),
        }
    }
    out
}

/// Append an element with escaped text; an empty string produces `<Name />`
/// (matches XmlSerializer's empty-element form for `""`).
pub(crate) fn push_element(out: &mut String, indent: usize, name: &str, value: &str) {
    for _ in 0..indent {
        out.push(' ');
    }
    out.push('<');
    out.push_str(name);
    if value.is_empty() {
        out.push_str(" />\r\n");
    } else {
        out.push('>');
        out.push_str(&escape_text(value));
        out.push_str("</");
        out.push_str(name);
        out.push_str(">\r\n");
    }
}

/// Append an element always written with an open/close tag even when empty
/// (used where the C# value is never empty, e.g. numbers and booleans).
pub(crate) fn push_element_raw(out: &mut String, indent: usize, name: &str, value: &str) {
    for _ in 0..indent {
        out.push(' ');
    }
    out.push('<');
    out.push_str(name);
    out.push('>');
    out.push_str(&escape_text(value));
    out.push_str("</");
    out.push_str(name);
    out.push_str(">\r\n");
}

/// Append `<Name />` on its own line.
pub(crate) fn push_empty_element(out: &mut String, indent: usize, name: &str) {
    for _ in 0..indent {
        out.push(' ');
    }
    out.push('<');
    out.push_str(name);
    out.push_str(" />\r\n");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_only_markup_chars() {
        assert_eq!(escape_text("a & b <c> \"d\" 'e'"), "a &amp; b &lt;c&gt; \"d\" 'e'");
        assert_eq!(escape_text("a\rb"), "a&#xD;b");
    }

    #[test]
    fn empty_string_becomes_self_closing() {
        let mut s = String::new();
        push_element(&mut s, 2, "DisplayName", "");
        assert_eq!(s, "  <DisplayName />\r\n");
    }
}
