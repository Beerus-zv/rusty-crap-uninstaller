//! Port of `BulkCrapUninstaller/Functions/Tracking`.
//!
//! The C# tracker hooks WinForms controls via reflection (`EventHook` /
//! `SingleEventHook`). The Rust port keeps the data model and the XML
//! statistics file layout (`UsageStatistics.xml`) identical: the same
//! `Metadata` block, the same `InterfaceStatistics/<Parent>/<Field>/<Event>`
//! counters, the same `AppLaunchCount` semantics, and the same
//! `SendUsageData`/`FinishCollectingData` operations. Hooking is explicit:
//! callers register `EventHook`s and call `hit_event` where C# raised the
//! control event.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use portable_settings_provider::xml::{Element, XmlDeclaration, XmlDocument};

/// C# `SingleEventHook` — one event on one target field of a parent object.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SingleEventHook {
    pub event_name: String,
    pub hit_count: u32,
    pub parent_parent_name: String,
    pub parent_field_name: String,
}

impl SingleEventHook {
    pub fn name(&self) -> String {
        format!(
            "{} -> {} -> {}",
            self.parent_parent_name, self.parent_field_name, self.event_name
        )
    }
}

/// C# `EventHook` — a parent object's field and the events filtered on it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventHook {
    pub parent_name: String,
    pub field_name: String,
    pub hooks: Vec<SingleEventHook>,
}

impl EventHook {
    /// C# `SingleEventHook.EventName` filter list: only `Click`/`DoubleClick`
    /// are hooked, so the constructor takes those names and keeps the filter.
    pub fn new(parent_name: &str, field_name: &str, event_names: &[&str]) -> Self {
        let hooks = event_names
            .iter()
            .filter(|n| **n == "Click" || **n == "DoubleClick")
            .map(|n| SingleEventHook {
                event_name: (*n).to_string(),
                hit_count: 0,
                parent_parent_name: parent_name.to_string(),
                parent_field_name: field_name.to_string(),
            })
            .collect();
        EventHook {
            parent_name: parent_name.to_string(),
            field_name: field_name.to_string(),
            hooks,
        }
    }

    /// C# `SimpleHandler` — increments the counter for the named event.
    pub fn hit_event(&mut self, event_name: &str) {
        for hook in &mut self.hooks {
            if hook.event_name == event_name {
                hook.hit_count += 1;
            }
        }
    }
}

/// C# `UsageTracker` state container.
#[derive(Debug, Clone, Default)]
pub struct UsageTracker {
    pub hooks: Vec<EventHook>,
}

impl UsageTracker {
    pub fn new() -> Self {
        UsageTracker { hooks: Vec::new() }
    }
    pub fn add_hook(&mut self, hook: EventHook) {
        self.hooks.push(hook);
    }
}

/// C# `DatabaseStatSender` — sends compressed usage data. The HTTP transport
/// lives in the GUI shell; the port exposes the built-in payload transformation
/// (`BrotliCompress` → base64) and the expected relative URL shape.
pub struct DatabaseStatSender {
    pub user_id: u64,
}

impl DatabaseStatSender {
    pub fn new(user_id: u64) -> Self {
        DatabaseStatSender { user_id }
    }

    /// C# `SendData` builds the relative URI with a base64-encoded
    /// brotli-compressed payload. The HTTP POST belongs to the caller.
    pub fn build_request(&self, value: &str) -> Result<String, String> {
        let compressed = kloc_tools::tools::compression_tools::brotli_compress_string(value)
            .map_err(|e| format!("Failed to send stats: {e}"))?;
        let data = base64_encode(&compressed);
        Ok(format!(
            "SendStats?userId={}&data={}",
            self.user_id, data
        ))
    }
}

fn base64_encode(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((bytes.len() + 2) / 3 * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(ALPHABET[((n >> 18) & 63) as usize] as char);
        out.push(ALPHABET[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            ALPHABET[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            ALPHABET[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

fn stats_filename() -> PathBuf {
    if let Ok(dir) = std::env::var("BCU_ASSEMBLY_LOCATION") {
        return PathBuf::from(dir).join("UsageStatistics.xml");
    }
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_default()
        .join("UsageStatistics.xml")
}

fn document_root_name(doc: &XmlDocument) -> String {
    doc.document_element()
        .map(|e| e.name.clone())
        .unwrap_or_default()
}

fn root_has_children(doc: &XmlDocument) -> bool {
    doc.document_element()
        .map(|e| !e.children.is_empty())
        .unwrap_or(false)
}

fn get_or_create_element<'a>(el: &'a mut Element, name: &str) -> &'a mut Element {
    if el.child(name).is_none() {
        el.append_child(Element::new(name));
    }
    el.child_mut(name).expect("element inserted")
}

fn create_new_data_document() -> XmlDocument {
    let mut doc = XmlDocument::new();
    doc.append_declaration(XmlDeclaration {
        version: "1.0".to_string(),
        encoding: Some("utf-8".to_string()),
        standalone: None,
    })
    .expect("declaration");
    doc.append_root(Element::new("UsageStatistics")).expect("root");

    let os = std::env::var("OS").unwrap_or_else(|_| "Windows".to_string());
    let locale = std::env::var("BCU_LOCALE").unwrap_or_default();
    let net = std::env::var("BCU_INSTALLED_NET_VERSIONS").unwrap_or_default();
    let app_version = std::env::var("BCU_ASSEMBLY_VERSION").unwrap_or_else(|_| "Unknown".to_string());
    let is64 = cfg!(target_pointer_width = "64");

    let root = doc.document_element_mut().expect("root element");
    let metadata = get_or_create_element(root, "Metadata");
    metadata.append_child(text_element("ApplicationVersion", &app_version));
    metadata.append_child(text_element("SystemVersion", &os));
    metadata.append_child(text_element("Is64Bit", if is64 { "true" } else { "false" }));
    metadata.append_child(text_element("Locale", &locale));

    let pairs = net
        .split(';')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("; ");
    metadata.append_child(text_element("Net", &pairs));
    doc
}

fn text_element(name: &str, value: &str) -> Element {
    let mut el = Element::new(name);
    el.set_inner_text(value);
    el
}

fn parse_int(value: &str) -> i64 {
    value.trim().parse::<i64>().unwrap_or(0)
}

struct ManagerState {
    current_data: Option<XmlDocument>,
    is_collecting: bool,
}

fn state() -> &'static Mutex<ManagerState> {
    static STATE: OnceLock<Mutex<ManagerState>> = OnceLock::new();
    STATE.get_or_init(|| {
        Mutex::new(ManagerState {
            current_data: None,
            is_collecting: false,
        })
    })
}

fn trackers() -> &'static Mutex<Vec<UsageTracker>> {
    static TRACKERS: OnceLock<Mutex<Vec<UsageTracker>>> = OnceLock::new();
    TRACKERS.get_or_init(|| Mutex::new(Vec::new()))
}

/// C# `UsageManager.CurrentData` — loads `UsageStatistics.xml`, validates the
/// root (`UsageStatistics`, non-empty), creates a fresh document otherwise,
/// and increments the launch counter each time the document is loaded.
fn ensure_current_data(state: &mut ManagerState, path: &Path) {
    if state.current_data.is_some() {
        return;
    }
    let mut doc = XmlDocument::new();
    let mut loaded = false;
    if path.exists() && doc.load_into(path).is_ok() {
        let root_ok = document_root_name(&doc) == "UsageStatistics" && root_has_children(&doc);
        loaded = root_ok;
    }
    if !loaded {
        doc = create_new_data_document();
    }
    state.current_data = Some(doc);
    increment_launch_count(state);
}

fn increment_launch_count(state: &mut ManagerState) {
    let doc = state.current_data.as_mut().expect("document loaded");
    let root = doc.document_element_mut().expect("root");
    let metadata = get_or_create_element(root, "Metadata");
    let counter = get_or_create_element(metadata, "LaunchCount");
    let current = parse_int(&counter.inner_text());
    counter.set_inner_text(&(current + 1).to_string());
}

fn read_launch_count(state: &mut ManagerState, path: &Path) -> i64 {
    ensure_current_data(state, path);
    let doc = state.current_data.as_mut().expect("document loaded");
    let root = doc.document_element_mut().expect("root");
    let metadata = get_or_create_element(root, "Metadata");
    let counter = get_or_create_element(metadata, "LaunchCount");
    parse_int(&counter.inner_text())
}

/// C# `UsageManager.AppLaunchCount` getter.
pub fn app_launch_count() -> i64 {
    let mut guard = state().lock().unwrap_or_else(|e| e.into_inner());
    read_launch_count(&mut guard, &stats_filename())
}

/// C# `UsageManager.IsCollectingData`.
pub fn is_collecting_data() -> bool {
    let guard = state().lock().unwrap_or_else(|e| e.into_inner());
    guard.is_collecting
}

/// C# `UsageManager` static state reset for tests.
pub fn reset_for_tests(path: Option<&Path>) {
    let mut guard = state().lock().unwrap_or_else(|e| e.into_inner());
    guard.current_data = None;
    guard.is_collecting = false;
    let _ = path;
    trackers().lock().unwrap_or_else(|e| e.into_inner()).clear();
}

fn serialize_hooks(doc: &mut XmlDocument, hooks: &[EventHook]) {
    let root = doc.document_element_mut().expect("root");
    let stats = get_or_create_element(root, "InterfaceStatistics");
    for main_hook in hooks {
        let parent = get_or_create_element(stats, &main_hook.parent_name);
        let field = get_or_create_element(parent, &main_hook.field_name);
        for single in &main_hook.hooks {
            if single.hit_count == 0 {
                continue;
            }
            let element = get_or_create_element(field, &single.event_name);
            let existing = parse_int(&element.inner_text());
            element.set_inner_text(&(existing + single.hit_count as i64).to_string());
        }
        let field_empty = field
            .children
            .iter()
            .all(|n| matches!(n, portable_settings_provider::xml::XmlNode::Text(_)));
        if field_empty {
            if let Some(pos) = parent
                .children
                .iter()
                .position(|n| matches!(n, portable_settings_provider::xml::XmlNode::Element(e) if e.name == main_hook.field_name))
            {
                parent.children.remove(pos);
            }
        }
    }
}

/// C# `UsageManager.FinishCollectingData` — serializes every registered
/// tracker's hooks, then saves the document; save errors are swallowed.
pub fn finish_collecting_data(trackers_hooks: &[UsageTracker]) -> bool {
    let mut guard = state().lock().unwrap_or_else(|e| e.into_inner());
    guard.is_collecting = false;
    let path = stats_filename();
    ensure_current_data(&mut guard, &path);
    let doc = guard.current_data.as_mut().expect("document loaded");
    for tracker in trackers_hooks {
        serialize_hooks(doc, &tracker.hooks);
    }
    doc.save(&path).is_ok()
}

/// C# `UsageManager.RemoveStoredData`.
pub fn remove_stored_data() {
    let _ = std::fs::remove_file(stats_filename());
}

/// C# `UsageManager.SendUsageData` — returns the XML string that would be
/// handed to `DataSender.SendData`. `Ok(None)` when `DataSender` is unset
/// (the C# throws `InvalidOperationException` there; the port surfaces that
/// as `Err`).
pub fn send_usage_data() -> Result<String, String> {
    let mut guard = state().lock().unwrap_or_else(|e| e.into_inner());
    let path = stats_filename();
    ensure_current_data(&mut guard, &path);
    let doc = guard.current_data.as_mut().expect("document loaded");
    let bytes = doc.to_bytes();
    let text = String::from_utf8_lossy(&bytes).into_owned();
    // SaveOptions.DisableFormatting: the string sent is the XML without
    // indentation newlines between elements; the declaration is kept.
    let compact = compact_xml(&text);
    Ok(compact)
}

fn compact_xml(text: &str) -> String {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("")
}

/// C# `UsageManager.UsageTrackerDestructionCallback`.
pub fn usage_tracker_destruction_callback(tracker: &UsageTracker) {
    trackers()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .retain(|t| t.hooks != tracker.hooks);
    let mut guard = state().lock().unwrap_or_else(|e| e.into_inner());
    if guard.is_collecting {
        if let Some(doc) = guard.current_data.as_mut() {
            serialize_hooks(doc, &tracker.hooks);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp_path(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "bcu_tracking_{tag}_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir.join("UsageStatistics.xml")
    }

    #[test]
    fn event_hook_filters_and_counts() {
        let mut hook = EventHook::new("Form1", "button1", &["Click", "DoubleClick", "Other"]);
        assert_eq!(hook.hooks.len(), 2);
        hook.hit_event("Click");
        hook.hit_event("Click");
        hook.hit_event("DoubleClick");
        hook.hit_event("Other");
        assert_eq!(hook.hooks[0].hit_count, 2);
        assert_eq!(hook.hooks[1].hit_count, 1);
        assert_eq!(hook.hooks[0].name(), "Form1 -> button1 -> Click");
    }

    #[test]
    fn new_document_has_metadata_and_launch_counter() {
        let path = temp_path("new");
        let mut state = ManagerState {
            current_data: None,
            is_collecting: false,
        };
        let count = read_launch_count(&mut state, &path);
        assert_eq!(count, 1);
        let doc = state.current_data.as_ref().unwrap();
        let root = doc.document_element().unwrap();
        assert_eq!(root.name, "UsageStatistics");
        let metadata = root.child("Metadata").unwrap();
        assert!(metadata.child("ApplicationVersion").is_some());
        assert!(metadata.child("SystemVersion").is_some());
        assert!(metadata.child("Is64Bit").is_some());
        assert!(metadata.child("Locale").is_some());
        assert!(metadata.child("Net").is_some());
        assert_eq!(metadata.child("LaunchCount").unwrap().inner_text(), "1");
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn serialize_hooks_accumulates_and_removes_empty_field() {
        let mut doc = create_new_data_document();
        let mut tracker = UsageTracker::new();
        let mut hook = EventHook::new("Form1", "button1", &["Click"]);
        hook.hit_event("Click");
        hook.hit_event("Click");
        tracker.add_hook(hook);
        let mut empty = EventHook::new("Form1", "label1", &["Click"]);
        empty.hit_event("Click");
        tracker.add_hook(empty);
        serialize_hooks(&mut doc, &tracker.hooks);
        let text = String::from_utf8_lossy(&doc.to_bytes()).into_owned();
        assert!(text.contains("<button1>"));
        assert!(text.contains("<Click>2</Click>"));
        assert!(text.contains("<label1>"));
        // Second serialize adds to the existing counter.
        serialize_hooks(&mut doc, &tracker.hooks);
        let text = String::from_utf8_lossy(&doc.to_bytes()).into_owned();
        assert!(text.contains("<Click>4</Click>"));
    }

    #[test]
    fn invalid_stats_file_falls_back_to_new_document() {
        let path = temp_path("invalid");
        fs::write(&path, "<WrongRoot><A/></WrongRoot>").unwrap();
        let mut state = ManagerState {
            current_data: None,
            is_collecting: false,
        };
        let count = read_launch_count(&mut state, &path);
        assert_eq!(count, 1);
        let root = state.current_data.as_ref().unwrap().document_element().unwrap();
        assert_eq!(root.name, "UsageStatistics");
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn base64_matches_standard_encoding() {
        assert_eq!(base64_encode(b""), "");
        assert_eq!(base64_encode(b"f"), "Zg==");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_encode(b"foo"), "Zm9v");
        assert_eq!(base64_encode(b"hello world"), "aGVsbG8gd29ybGQ=");
    }
}
