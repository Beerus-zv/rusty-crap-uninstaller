//! Port of `Klocman.Extensions.DictionaryExtensions` (`C# DictionaryExtensions.cs`).
//!
//! XML format matches `XmlSerializer` over `List<Entry>` where
//! `Entry` has public fields `Key` and `Value`:
//! `<ArrayOfEntry><Entry><Key>...</Key><Value>...</Value></Entry>...</ArrayOfEntry>`.

use std::collections::HashMap;
use std::io::{Read, Write};

use quick_xml::events::Event;
use quick_xml::Reader;

fn escape_text(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Serialize a string dictionary as `ArrayOfEntry` XML.
pub fn serialize_dictionary<W: Write>(
    dictionary: &HashMap<String, String>,
    writer: &mut W,
) -> Result<(), quick_xml::Error> {
    writer.write_all(b"<ArrayOfEntry>")?;
    let mut keys: Vec<&String> = dictionary.keys().collect();
    keys.sort();
    for key in keys {
        let value = &dictionary[key];
        write!(
            writer,
            "<Entry><Key>{}</Key><Value>{}</Value></Entry>",
            escape_text(key),
            escape_text(value)
        )?;
    }
    writer.write_all(b"</ArrayOfEntry>")?;
    Ok(())
}

/// Deserialize `ArrayOfEntry` XML into the dictionary. Clears it first,
/// matching the C# `dictionary.Clear()`.
pub fn deserialize_dictionary<R: Read>(
    dictionary: &mut HashMap<String, String>,
    reader: R,
) -> Result<(), String> {
    dictionary.clear();
    let mut xml = String::new();
    let mut rdr = reader;
    rdr.read_to_string(&mut xml)
        .map_err(|e| format!("Reader didn't contain valid data: {e}"))?;
    let mut reader = Reader::from_str(&xml);
    reader.config_mut().trim_text(false);
    let mut current: Option<String> = None; // "Key" or "Value"
    let mut key: Option<String> = None;
    let mut value: Option<String> = None;
    let mut text_acc = String::new();
    let mut saw_root = false;

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let name = e.name();
                match name.as_ref() {
                    "ArrayOfEntry" => saw_root = true,
                    "Entry" => {
                        key = None;
                        value = None;
                    }
                    "Key" => {
                        current = Some("Key".to_string());
                        text_acc.clear();
                    }
                    "Value" => {
                        current = Some("Value".to_string());
                        text_acc.clear();
                    }
                    _ => {}
                }
            }
            Ok(Event::Text(t)) => {
                if current.is_some() {
                    text_acc.push_str(&t);
                }
            }
            Ok(Event::GeneralRef(r)) => {
                if current.is_some() {
                    if let Ok(Some(ch)) = r.resolve_char_ref() {
                        text_acc.push(ch);
                    } else {
                        let name: &str = r.as_ref();
                        match name {
                            "amp" => text_acc.push('&'),
                            "lt" => text_acc.push('<'),
                            "gt" => text_acc.push('>'),
                            "quot" => text_acc.push('"'),
                            "apos" => text_acc.push('\''),
                            other => {
                                text_acc.push('&');
                                text_acc.push_str(other);
                                text_acc.push(';');
                            }
                        }
                    }
                }
            }
            Ok(Event::CData(t)) => {
                if current.is_some() {
                    text_acc.push_str(&t);
                }
            }
            Ok(Event::End(e)) => {
                let name = e.name();
                match name.as_ref() {
                    "Key" => {
                        current = None;
                        key = Some(text_acc.clone());
                    }
                    "Value" => {
                        current = None;
                        value = Some(text_acc.clone());
                    }
                    "Entry" => {
                        if let (Some(k), Some(v)) = (key.take(), value.take()) {
                            dictionary.insert(k, v);
                        }
                    }
                    "ArrayOfEntry" => {}
                    _ => {}
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("Reader didn't contain valid data: {e}")),
            _ => {}
        }
    }

    if !saw_root {
        return Err("Reader didn't contain valid data".to_string());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let mut d = HashMap::new();
        d.insert("a".to_string(), "1".to_string());
        d.insert("b&c".to_string(), "<x>".to_string());
        let mut out = Vec::new();
        serialize_dictionary(&d, &mut out).unwrap();
        let mut parsed = HashMap::new();
        deserialize_dictionary(&mut parsed, &out[..]).unwrap();
        assert_eq!(d, parsed);
    }

    #[test]
    fn clears_before_deserialize() {
        let mut d = HashMap::new();
        d.insert("old".to_string(), "x".to_string());
        let xml = b"<ArrayOfEntry><Entry><Key>k</Key><Value>v</Value></Entry></ArrayOfEntry>";
        deserialize_dictionary(&mut d, &xml[..]).unwrap();
        assert_eq!(d.len(), 1);
        assert_eq!(d.get("k").map(String::as_str), Some("v"));
    }
}
