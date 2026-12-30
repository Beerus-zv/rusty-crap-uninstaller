//! Port of `UninstallTools/CustomNotesManager.cs`.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use quick_xml::events::Event;
use quick_xml::Reader;

use crate::config::UninstallToolsGlobalConfig;
use crate::xml;

const XML_DECLARATION: &str = "<?xml version=\"1.0\" encoding=\"utf-8\"?>";
const ARRAY_OPEN: &str = "<ArrayOfNoteEntry xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" xmlns:xsd=\"http://www.w3.org/2001/XMLSchema\">";

/// `CustomNotesManager.NoteEntry` serialized shape.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteEntry {
    pub cache_id: String,
    pub note: String,
}

struct NotesState {
    path: PathBuf,
    loaded: bool,
    /// Insertion-ordered pairs mirroring Dictionary enumeration order.
    entries: Vec<(String, String)>,
}

impl NotesState {
    fn ensure_loaded(&mut self) {
        if self.loaded {
            return;
        }
        self.loaded = true;
        if self.path.is_file() {
            match load_entries_from_file(&self.path) {
                Ok(loaded) => {
                    let mut entries: Vec<(String, String)> = Vec::new();
                    for entry in loaded {
                        if entry.cache_id.is_empty() || entry.note.is_empty() {
                            continue;
                        }
                        if let Some(existing) = entries.iter_mut().find(|(k, _)| k == &entry.cache_id) {
                            existing.1 = entry.note;
                        } else {
                            entries.push((entry.cache_id, entry.note));
                        }
                    }
                    self.entries = entries;
                }
                Err(message) => {
                    println!("Failed to load CustomNotes.xml: {message}");
                }
            }
        }
    }
}

fn notes_file_path() -> PathBuf {
    Path::new(UninstallToolsGlobalConfig::assembly_location()).join("CustomNotes.xml")
}

fn state() -> &'static Mutex<NotesState> {
    static STATE: OnceLock<Mutex<NotesState>> = OnceLock::new();
    STATE.get_or_init(|| {
        Mutex::new(NotesState {
            path: notes_file_path(),
            loaded: false,
            entries: Vec::new(),
        })
    })
}

/// Port of the static `CustomNotesManager` class.
pub struct CustomNotesManager;

impl CustomNotesManager {
    /// `GetNote(string cacheId)`.
    pub fn get_note(cache_id: Option<&str>) -> String {
        let cache_id = match cache_id {
            Some(id) if !id.is_empty() => id,
            _ => return String::new(),
        };
        let mut guard = match state().lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        guard.ensure_loaded();
        guard
            .entries
            .iter()
            .find(|(k, _)| k == cache_id)
            .map(|(_, v)| v.clone())
            .unwrap_or_default()
    }

    /// `SetNote(string cacheId, string note)`: an empty note removes the entry;
    /// both cases persist the file. IO/format failures print and are swallowed.
    pub fn set_note(cache_id: Option<&str>, note: Option<&str>) {
        let cache_id = match cache_id {
            Some(id) if !id.is_empty() => id,
            _ => return,
        };
        let note = note.unwrap_or("");
        let mut guard = match state().lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        guard.ensure_loaded();

        if note.is_empty() {
            guard.entries.retain(|(k, _)| k != cache_id);
        } else if let Some(existing) = guard.entries.iter_mut().find(|(k, _)| k == cache_id) {
            existing.1 = note.to_string();
        } else {
            guard.entries.push((cache_id.to_string(), note.to_string()));
        }

        let entries: Vec<NoteEntry> = guard
            .entries
            .iter()
            .map(|(k, v)| NoteEntry {
                cache_id: k.clone(),
                note: v.clone(),
            })
            .collect();
        if let Err(message) = save_entries_to_file(&guard.path, &entries) {
            println!("Failed to save CustomNotes.xml: {message}");
        }
    }
}

/// Serialize the note list exactly like `XmlSerializer` writes
/// `List<CustomNotesManager.NoteEntry>` (UTF-8, CRLF, two-space indent).
pub fn serialize_notes(entries: &[NoteEntry]) -> String {
    let mut out = String::new();
    out.push_str(XML_DECLARATION);
    out.push_str("\r\n");
    if entries.is_empty() {
        // XmlSerializer closes the root directly after the attribute list.
        out.push_str(ARRAY_OPEN.trim_end_matches('>'));
        out.push_str(" />");
        return out;
    }
    out.push_str(ARRAY_OPEN);
    out.push_str("\r\n");
    for entry in entries {
        out.push_str("  <NoteEntry>\r\n");
        xml::push_element(&mut out, 4, "CacheId", &entry.cache_id);
        xml::push_element(&mut out, 4, "Note", &entry.note);
        out.push_str("  </NoteEntry>\r\n");
    }
    out.push_str("</ArrayOfNoteEntry>");
    out
}

/// Write the list to disk as UTF-8 without BOM.
pub fn save_entries_to_file(path: &Path, entries: &[NoteEntry]) -> Result<(), String> {
    let text = serialize_notes(entries);
    std::fs::write(path, text.as_bytes()).map_err(|e| e.to_string())
}

fn push_reference(buf: &mut String, e: &quick_xml::events::BytesRef) -> Result<(), String> {
    match e.resolve_char_ref().map_err(|err| err.to_string())? {
        Some(ch) => buf.push(ch),
        None => {
            if let Some(entity) = quick_xml::escape::resolve_predefined_entity(e) {
                buf.push_str(entity);
            } else {
                return Err(format!("unknown entity &{};", e.as_ref()));
            }
        }
    }
    Ok(())
}

/// Parse an `ArrayOfNoteEntry` XML document. Returns an error string matching
/// the shape of the exception message the C# static constructor prints.
pub fn parse_notes_xml(text: &str) -> Result<Vec<NoteEntry>, String> {
    let mut reader = Reader::from_str(text);
    let mut entries: Vec<NoteEntry> = Vec::new();
    let mut current: Option<NoteEntry> = None;
    let mut collecting: Option<&'static str> = None;
    let mut buffer = String::new();
    let mut saw_root = false;

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let name = e.local_name().as_ref().to_string();
                if !saw_root {
                    saw_root = true;
                    if name != "ArrayOfNoteEntry" {
                        return Err(format!("<{name} xmlns=''> was not expected."));
                    }
                    continue;
                }
                match name.as_str() {
                    "NoteEntry" => {
                        current = Some(NoteEntry {
                            cache_id: String::new(),
                            note: String::new(),
                        });
                    }
                    "CacheId" if current.is_some() => {
                        collecting = Some("CacheId");
                        buffer.clear();
                    }
                    "Note" if current.is_some() => {
                        collecting = Some("Note");
                        buffer.clear();
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(e)) => {
                let name = e.local_name().as_ref().to_string();
                if !saw_root {
                    saw_root = true;
                    if name != "ArrayOfNoteEntry" {
                        return Err(format!("<{name} xmlns=''> was not expected."));
                    }
                    continue;
                }
                if name == "NoteEntry" {
                    entries.push(NoteEntry {
                        cache_id: String::new(),
                        note: String::new(),
                    });
                }
            }
            Ok(Event::Text(e)) => {
                if collecting.is_some() {
                    buffer.push_str(e.as_ref());
                }
            }
            Ok(Event::GeneralRef(e)) => {
                if collecting.is_some() {
                    push_reference(&mut buffer, &e)?;
                }
            }
            Ok(Event::CData(e)) => {
                if collecting.is_some() {
                    let raw = e.as_ref();
                    buffer.push_str(raw);
                }
            }
            Ok(Event::End(e)) => {
                let name = e.local_name().as_ref().to_string();
                match name.as_str() {
                    "CacheId" => {
                        if let Some(entry) = current.as_mut() {
                            entry.cache_id = std::mem::take(&mut buffer);
                        }
                        collecting = None;
                    }
                    "Note" => {
                        if let Some(entry) = current.as_mut() {
                            entry.note = std::mem::take(&mut buffer);
                        }
                        collecting = None;
                    }
                    "NoteEntry" => {
                        if let Some(entry) = current.take() {
                            entries.push(entry);
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(err) => return Err(err.to_string()),
        }
    }
    if !saw_root {
        return Err("Root element is missing.".to_string());
    }
    Ok(entries)
}

/// Read a notes file, honouring UTF-16/UTF-8 BOMs like `StreamReader`.
pub fn load_entries_from_file(path: &Path) -> Result<Vec<NoteEntry>, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let text = decode_text(&bytes);
    parse_notes_xml(&text)
}

fn decode_text(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xFF, 0xFE]) {
        let units: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16_lossy(&units)
    } else if bytes.starts_with(&[0xFE, 0xFF]) {
        let units: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16_lossy(&units)
    } else if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        String::from_utf8_lossy(&bytes[3..]).to_string()
    } else {
        String::from_utf8_lossy(bytes).to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serialize_matches_xmlserializer() {
        let entries = vec![NoteEntry {
            cache_id: "k".to_string(),
            note: "hello < & >".to_string(),
        }];
        let xml = serialize_notes(&entries);
        let expected = concat!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\r\n",
            "<ArrayOfNoteEntry xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" xmlns:xsd=\"http://www.w3.org/2001/XMLSchema\">\r\n",
            "  <NoteEntry>\r\n",
            "    <CacheId>k</CacheId>\r\n",
            "    <Note>hello &lt; &amp; &gt;</Note>\r\n",
            "  </NoteEntry>\r\n",
            "</ArrayOfNoteEntry>"
        );
        assert_eq!(xml, expected);
    }

    #[test]
    fn serialize_empty_is_self_closing() {
        assert_eq!(
            serialize_notes(&[]),
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\r\n<ArrayOfNoteEntry xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" xmlns:xsd=\"http://www.w3.org/2001/XMLSchema\" />"
        );
    }

    #[test]
    fn parse_round_trip() {
        let entries = vec![
            NoteEntry {
                cache_id: "a&b".to_string(),
                note: "line1\r\nline2 <x>".to_string(),
            },
            NoteEntry {
                cache_id: "c".to_string(),
                note: "note".to_string(),
            },
        ];
        let xml = serialize_notes(&entries);
        let parsed = parse_notes_xml(&xml).unwrap();
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].cache_id, "a&b");
        assert_eq!(parsed[1].note, "note");
    }

    #[test]
    fn parse_empty_list() {
        let parsed = parse_notes_xml(&serialize_notes(&[])).unwrap();
        assert!(parsed.is_empty());
    }

    #[test]
    fn parse_rejects_wrong_root() {
        let err = parse_notes_xml("<Other />").unwrap_err();
        assert!(err.contains("was not expected"));
    }

    #[test]
    fn file_round_trip_and_filtering() {
        let dir = std::env::temp_dir().join(format!(
            "bcu_notes_test_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("CustomNotes.xml");

        let entries = vec![
            NoteEntry {
                cache_id: "keep".to_string(),
                note: "n1".to_string(),
            },
            NoteEntry {
                cache_id: "".to_string(),
                note: "drop".to_string(),
            },
        ];
        save_entries_to_file(&file, &entries).unwrap();
        let raw = std::fs::read(&file).unwrap();
        assert!(!raw.starts_with(&[0xEF, 0xBB, 0xBF]));
        let loaded = load_entries_from_file(&file).unwrap();
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded[0].note, "n1");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
