//! Port of `Klocman.Tools.SerializationTools` (C# `Tools/SerializationTools.cs`).
//!
//! The XML serialization helpers themselves are replaced by serde/quick-xml in
//! the owning crates; what is shared here is the invalid-XML-character
//! sanitizer plus the dictionary wrapper data shape.

/// `SerializationTools.SanitizeInvalidXmlCharacters`.
///
/// Walks Unicode scalar values (the C# `EnumerateRunes`). Valid XML chars:
/// TAB, LF, CR, U+0020..=U+D7FF, U+E000..=U+FFFD, U+10000..=U+10FFFF.
/// Returns the input unchanged when every rune is valid (C# `output == null`).
pub fn sanitize_invalid_xml_characters(input: &str) -> String {
    if input.is_empty() {
        return String::new();
    }
    if input.chars().all(is_valid_xml_character) {
        return input.to_string();
    }
    input.chars().filter(|&c| is_valid_xml_character(c)).collect()
}

fn is_valid_xml_character(value: char) -> bool {
    let v = value as u32;
    v == 0x9
        || v == 0xA
        || v == 0xD
        || (0x20..=0xD7FF).contains(&v)
        || (0xE000..=0xFFFD).contains(&v)
        || (0x10000..=0x10FFFF).contains(&v)
}

/// `SerializationTools.DictSerializeData<TKey, TValue>`.
/// XML element names follow the C# Auto-Property order: `Data`, then `Key`
/// (declaration order in the class is `Data` then `Key`).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DictSerializeData<TKey, TValue> {
    #[serde(rename = "Data")]
    pub data: TValue,
    #[serde(rename = "Key")]
    pub key: TKey,
}

impl<TKey, TValue> DictSerializeData<TKey, TValue> {
    pub fn new(key: TKey, data: TValue) -> Self {
        Self { data, key }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_chars_pass_through() {
        assert_eq!(sanitize_invalid_xml_characters("hello\tworld\r\n"), "hello\tworld\r\n");
        assert_eq!(sanitize_invalid_xml_characters("café 😀"), "café 😀");
        assert_eq!(sanitize_invalid_xml_characters(""), "");
    }

    #[test]
    fn invalid_control_chars_removed() {
        assert_eq!(sanitize_invalid_xml_characters("a\u{0}b\u{1}c"), "abc");
        assert_eq!(sanitize_invalid_xml_characters("a\u{b}b\u{c}c"), "abc");
        // Noncharacters U+FFFE/U+FFFF are outside the valid range too.
        assert_eq!(sanitize_invalid_xml_characters("a\u{FFFE}b"), "ab");
        // U+FFFD is valid.
        assert_eq!(sanitize_invalid_xml_characters("a\u{FFFD}b"), "a\u{FFFD}b");
    }

    #[test]
    fn dict_data_shape() {
        let d = DictSerializeData::new("k".to_string(), 42);
        assert_eq!(d.key, "k");
        assert_eq!(d.data, 42);
    }
}
