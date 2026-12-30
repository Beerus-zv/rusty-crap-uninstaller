//! Port of `Functions/ApplicationList/*` (non-UI parts): colours, constants,
//! list view delegates, certificate cache, filter configurator, post-processor
//! state machine and list view updater state helpers.
//!
//! WinForms/ObjectListView widgets are owned by `rcu-gui`; every pure decision
//! (cell text, group key, colour, filter predicate, cache I/O) lives here.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use app_model::entry::ApplicationUninstallerEntry;
use app_model::lists::{ComparisonMethod, Filter, FilterCondition};
use app_model::uninstaller_type::UninstallerType;
use kloc_tools::extensions::bool_ext;
use kloc_tools::extensions::string_ext;
use kloc_tools::io::file_size::FileSize;
use kloc_tools::properties::COMMON_UNKNOWN;
use kloc_tools::tools::{guid_tools, path_tools, process_tools};
use serde::{Deserialize, Serialize};

// --- Localisable strings (BulkCrapUninstaller/Properties/Localisable.resx) --

pub const EMPTY: &str = "Empty";
pub const NOT_AVAILABLE: &str = "Not available";
pub const GUID_FOUND: &str = "GUID found";
pub const GUID_MISSING: &str = "GUID missing";
pub const CERTIFICATE_COLUMN_NOT_FOUND: &str = "Not found";
pub const CERTIFICATE_COLUMN_VERIFIED: &str = "Verified";
pub const CERTIFICATE_COLUMN_UNVERIFIED: &str = "Unverified";
pub const INTEGRITY_COLUMN_INVALID: &str = "No uninstaller";
pub const INTEGRITY_COLUMN_UNREGISTERED: &str = "No registry";
pub const INTEGRITY_COLUMN_GOOD: &str = "Good";
pub const SEARCH_NOTHING_FOUND_MESSAGE: &str = "No applications matched the search";

// --- Colours ---------------------------------------------------------------

/// C# `System.Drawing.Color` as packed ARGB (`0xAARRGGBB`).
pub type Argb = u32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ApplicationListColors {
    pub verified_color: Argb,
    pub unverified_color: Argb,
    pub invalid_color: Argb,
    pub unregistered_color: Argb,
    pub windows_feature_color: Argb,
    pub windows_store_app_color: Argb,
}

impl ApplicationListColors {
    pub const fn new(
        verified_color: Argb,
        unverified_color: Argb,
        invalid_color: Argb,
        unregistered_color: Argb,
        windows_feature_color: Argb,
        windows_store_app_color: Argb,
    ) -> Self {
        Self {
            verified_color,
            unverified_color,
            invalid_color,
            unregistered_color,
            windows_feature_color,
            windows_store_app_color,
        }
    }

    pub const NORMAL: Self = Self::new(
        0xffccffcc, 0xffbbddff, 0xffE0E0E0, 0xffffdbcd, 0xffe7cfff, 0xffa3ffff,
    );

    pub const COLOR_BLIND: Self = Self::new(
        0xfff6382d, 0xfffc8d59, 0xff5189d3, 0xff91bfdb, 0xfffee090, 0xffc9dade,
    );

    pub const EMPTY_COLOR: Argb = 0x00000000;

    pub fn pick(color_blind: bool) -> Self {
        if color_blind {
            Self::COLOR_BLIND
        } else {
            Self::NORMAL
        }
    }
}

// --- Settings subset used by list presentation -----------------------------

/// The `Settings.Default` flags the application-list functions consult.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ListSettings {
    pub advanced_test_certificates: bool,
    pub advanced_highlight_special: bool,
    pub advanced_test_invalid: bool,
    pub advanced_display_orphans: bool,
    pub filter_hide_microsoft: bool,
    pub filter_show_store_apps: bool,
    pub filter_show_win_features: bool,
    pub filter_show_protected: bool,
    pub filter_show_system_components: bool,
    pub filter_show_updates: bool,
    pub filter_show_tweaks: bool,
    pub misc_colorblind: bool,
}

impl Default for ListSettings {
    fn default() -> Self {
        Self {
            advanced_test_certificates: false,
            advanced_highlight_special: true,
            advanced_test_invalid: true,
            advanced_display_orphans: true,
            filter_hide_microsoft: false,
            filter_show_store_apps: true,
            filter_show_win_features: true,
            filter_show_protected: true,
            filter_show_system_components: true,
            filter_show_updates: true,
            filter_show_tweaks: true,
            misc_colorblind: false,
        }
    }
}

// --- ApplicationListConstants ----------------------------------------------

pub fn colors_for(settings: &ListSettings) -> ApplicationListColors {
    ApplicationListColors::pick(settings.misc_colorblind)
}

/// `GetApplicationCertificateText`. `None` mirrors the C# null entry.
pub fn application_certificate_text(
    entry: Option<&ApplicationUninstallerEntry>,
    settings: &ListSettings,
) -> String {
    let Some(entry) = entry else {
        return EMPTY.to_string();
    };
    if !settings.advanced_test_certificates {
        return COMMON_UNKNOWN.to_string();
    }
    match entry.is_certificate_valid(true) {
        None => CERTIFICATE_COLUMN_NOT_FOUND.to_string(),
        Some(true) => CERTIFICATE_COLUMN_VERIFIED.to_string(),
        Some(false) => CERTIFICATE_COLUMN_UNVERIFIED.to_string(),
    }
}

/// `GetApplicationIntegrityText`: either one label or two joined by the caller
/// (the original returns `string[]` and the column converter joins `", "`).
pub fn application_integrity_text(entry: Option<&ApplicationUninstallerEntry>) -> Vec<&'static str> {
    let Some(entry) = entry else {
        return vec![EMPTY];
    };
    let missing_registry = entry.is_orphaned || !entry.is_registered;
    let missing_uninstaller = !entry.is_valid;
    if missing_registry && missing_uninstaller {
        return vec![INTEGRITY_COLUMN_INVALID, INTEGRITY_COLUMN_UNREGISTERED];
    }
    if missing_registry {
        return vec![INTEGRITY_COLUMN_UNREGISTERED];
    }
    if missing_uninstaller {
        return vec![INTEGRITY_COLUMN_INVALID];
    }
    vec![INTEGRITY_COLUMN_GOOD]
}

pub fn application_integrity_text_pretty(entry: Option<&ApplicationUninstallerEntry>) -> String {
    application_integrity_text(entry).join(", ")
}

/// `GetApplicationBackColor`; `None` = `Color.Empty`.
pub fn application_back_color(
    entry: &ApplicationUninstallerEntry,
    settings: &ListSettings,
) -> Option<Argb> {
    let colors = colors_for(settings);
    if settings.advanced_highlight_special {
        if entry.uninstaller_kind == UninstallerType::WindowsFeature {
            return Some(colors.windows_feature_color);
        }
        if entry.uninstaller_kind == UninstallerType::StoreApp {
            return Some(colors.windows_store_app_color);
        }
        if entry.is_orphaned {
            return Some(colors.unregistered_color);
        }
    }
    if !entry.is_valid && settings.advanced_test_invalid {
        return Some(colors.invalid_color);
    }
    if settings.advanced_test_certificates {
        if let Some(valid) = entry.is_certificate_valid(true) {
            return Some(if valid {
                colors.verified_color
            } else {
                colors.unverified_color
            });
        }
    }
    None
}

/// `GetApplicationTreemapColor`; always returns a colour (white fallback).
pub fn application_treemap_color(
    entry: &ApplicationUninstallerEntry,
    settings: &ListSettings,
) -> Argb {
    let colors = colors_for(settings);
    if entry.uninstaller_kind == UninstallerType::WindowsFeature {
        return colors.windows_feature_color;
    }
    if entry.uninstaller_kind == UninstallerType::StoreApp {
        return colors.windows_store_app_color;
    }
    if entry.is_orphaned {
        return colors.unregistered_color;
    }
    if !entry.is_valid {
        return colors.invalid_color;
    }
    if settings.advanced_test_certificates {
        if let Some(valid) = entry.is_certificate_valid(true) {
            return if valid {
                colors.verified_color
            } else {
                colors.unverified_color
            };
        }
    }
    0xffffffff
}

// --- ListViewDelegates -----------------------------------------------------

pub fn aspect_to_string_converter(size_kb: i64) -> String {
    FileSize::new(size_kb).to_string()
}

pub fn bool_to_yes_no(value: Option<bool>) -> &'static str {
    match value {
        None => bool_ext::null_bool_to_yes_no(None),
        Some(v) => bool_ext::to_yes_no(v),
    }
}

pub fn column_guid_aspect(entry: &ApplicationUninstallerEntry) -> String {
    if entry.bundle_provider_key != guid_tools::EMPTY {
        guid_tools::format_guid(&entry.bundle_provider_key).to_uppercase()
    } else {
        String::new()
    }
}

/// Mirrors the C# bug: returns `GuidFound` when the key *is* empty.
pub fn column_guid_group_key(entry: &ApplicationUninstallerEntry) -> String {
    if entry.bundle_provider_key == guid_tools::EMPTY {
        GUID_FOUND.to_string()
    } else {
        GUID_MISSING.to_string()
    }
}

fn get_fuzzy_directory(full_command: Option<&str>) -> String {
    let Some(full_command) = full_command else {
        return EMPTY.to_string();
    };
    if full_command.is_empty() {
        return EMPTY.to_string();
    }
    if full_command
        .to_ascii_lowercase()
        .starts_with("msiexec")
        || full_command
            .to_ascii_lowercase()
            .contains("msiexec.exe")
    {
        return "MsiExec".to_string();
    }
    if full_command.contains('\\') {
        let mut str_out = match process_tools::separate_args_from_command(full_command) {
            Ok(cmd) => cmd.file_name,
            Err(_) => full_command.to_string(),
        };
        str_out = path_get_directory_name(&str_out);
        str_out = path_tools::get_path_up_to_level(&str_out, 1);
        if !str_out.is_empty() {
            return path_tools::path_to_normal_case(&str_out);
        }
    }
    EMPTY.to_string()
}

/// `.NET Path.GetDirectoryName`.
fn path_get_directory_name(path: &str) -> String {
    if path.is_empty() {
        return String::new();
    }
    let p = path.replace('/', "\\");
    match p.rfind('\\') {
        None => String::new(),
        Some(0) => {
            if p.as_bytes().get(1) == Some(&b':') {
                p[..2].to_string()
            } else {
                String::new()
            }
        }
        Some(i) => {
            if i == 2 && p.as_bytes().get(1) == Some(&b':') {
                p[..3].to_string()
            } else {
                p[..i].to_string()
            }
        }
    }
}

pub fn column_install_location_group_key(entry: &ApplicationUninstallerEntry) -> String {
    get_fuzzy_directory(entry.install_location())
}

pub fn column_install_source_group_key(entry: &ApplicationUninstallerEntry) -> String {
    get_fuzzy_directory(entry.install_source())
}

pub fn column_publisher_group_key(entry: &ApplicationUninstallerEntry) -> String {
    let trimmed = entry.publisher_trimmed();
    if trimmed.is_empty() {
        COMMON_UNKNOWN.to_string()
    } else {
        trimmed
    }
}

pub fn column_quiet_uninstall_string_group_key(entry: &ApplicationUninstallerEntry) -> String {
    get_fuzzy_directory(entry.quiet_uninstall_string.as_deref())
}

pub fn column_size_aspect(entry: &ApplicationUninstallerEntry) -> i64 {
    entry.estimated_size.get_kb_size(false)
}

pub fn column_uninstall_string_group_key(entry: &ApplicationUninstallerEntry) -> String {
    get_fuzzy_directory(entry.uninstall_string_opt())
}

/// `GetFirstCharGroupKeyGetter`.
pub fn first_char_group_key(entry: &ApplicationUninstallerEntry) -> String {
    let display_name = entry.display_name();
    if display_name.is_empty() {
        return EMPTY.to_string();
    }
    let stripped = string_ext::strip_accents(&display_name);
    match stripped.chars().find(|c| !c.is_whitespace()) {
        None => EMPTY.to_string(),
        Some(c) => c.to_uppercase().collect(),
    }
}

/// `DisplayVersionGroupKeyGetter`.
pub fn display_version_group_key(entry: &ApplicationUninstallerEntry) -> String {
    let Some(version) = entry.display_version.as_deref() else {
        return COMMON_UNKNOWN.to_string();
    };
    if version.is_empty() {
        return COMMON_UNKNOWN.to_string();
    }
    match version.find('.') {
        Some(i) if i > 0 => format!("{}.x", &version[..i]),
        _ => version.to_string(),
    }
}

pub fn column_size_group_key(entry: &ApplicationUninstallerEntry) -> i64 {
    entry.estimated_size.get_rounded_kb_size()
}

/// `GroupKeyToTitleConverter` for the size column.
pub fn size_group_key_to_title(size_kb: i64) -> String {
    if size_kb > 0 {
        FileSize::new(size_kb).get_unit_name().to_string()
    } else {
        COMMON_UNKNOWN.to_string()
    }
}

/// `CleanupUninstallString`. `assembly_location` mirrors
/// `Program.AssemblyLocation.FullName` (exe path, including `.exe`).
pub fn cleanup_uninstall_string(uninstall_string: Option<&str>, assembly_location: &str) -> String {
    let Some(uninstall_string) = uninstall_string else {
        return String::new();
    };
    let trim = format!("\"{}\\", assembly_location);
    if uninstall_string
        .to_ascii_lowercase()
        .starts_with(&trim.to_ascii_lowercase())
    {
        let mut trimmed = uninstall_string[trim.len()..].to_string();
        if let Some(idx) = trimmed.find('"') {
            trimmed.remove(idx);
            return trimmed;
        }
    }
    uninstall_string.to_string()
}

pub fn column_uninstall_string(
    entry: &ApplicationUninstallerEntry,
    assembly_location: &str,
) -> String {
    cleanup_uninstall_string(entry.uninstall_string_opt(), assembly_location)
}

pub fn column_quiet_uninstall_string(
    entry: &ApplicationUninstallerEntry,
    assembly_location: &str,
) -> String {
    cleanup_uninstall_string(
        entry.quiet_uninstall_string.as_deref(),
        assembly_location,
    )
}

/// `AboutUrl` column group key: URI host or `Empty`.
pub fn column_about_group_key(entry: &ApplicationUninstallerEntry) -> String {
    match entry.get_about_uri() {
        Some(uri) => match uri_host(&uri) {
            Some(host) => host,
            None => EMPTY.to_string(),
        },
        None => EMPTY.to_string(),
    }
}

fn uri_host(uri: &str) -> Option<String> {
    let rest = uri.split("://").nth(1).unwrap_or(uri);
    let authority = rest.split(['/', '?', '#']).next()?;
    let host = authority.rsplit('@').next()?;
    let host = host.split(':').next()?;
    if host.is_empty() {
        None
    } else {
        Some(host.to_string())
    }
}

/// InstallDate cell text (`AspectToStringConverter`).
pub fn install_date_text(entry: &ApplicationUninstallerEntry) -> String {
    let date = entry.install_date.date();
    if date.is_min_value() {
        EMPTY.to_string()
    } else {
        date.to_short_date_string()
    }
}

// --- CertificateCache ------------------------------------------------------

/// C# `CertCacheEntry`: `Valid` plus `CertData` (only `CertData` is serialized;
/// `Cert` is `[XmlIgnore]`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CertCacheEntry {
    #[serde(rename = "Valid")]
    pub valid: bool,
    #[serde(rename = "CertData")]
    pub cert_data: Vec<u8>,
}

/// XML serializer base64 for `byte[]`.
fn base64_encode(data: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((n >> 6) & 63) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(n & 63) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let mut vals: Vec<u8> = Vec::with_capacity(text.len());
    for b in text.bytes() {
        if b.is_ascii_whitespace() {
            continue;
        }
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => 64,
            _ => return None,
        };
        vals.push(v);
    }
    if vals.len() % 4 != 0 {
        return None;
    }
    let mut out = Vec::with_capacity(vals.len() / 4 * 3);
    for chunk in vals.chunks(4) {
        let a = chunk[0];
        let b = chunk[1];
        if a == 64 || b == 64 {
            return None;
        }
        let c = chunk[2];
        let d = chunk[3];
        let n = ((a as u32) << 18) | ((b as u32) << 12) | (((c & 63) as u32) << 6) | (d & 63) as u32;
        out.push((n >> 16) as u8);
        if c != 64 {
            out.push((n >> 8) as u8);
            if d != 64 {
                out.push(n as u8);
            }
        } else if d != 64 {
            return None;
        }
    }
    Some(out)
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// `SerializationTools.SerializeDictionary<string, CertCacheEntry>`.
/// `XmlSerializer` root: `ArrayOfDictSerializeDataOfStringCertCacheEntry`,
/// item: `DictSerializeDataOfStringCertCacheEntry` with `Data` then `Key`.
pub fn serialize_cert_cache(entries: &BTreeMap<String, CertCacheEntry>) -> String {
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\
         <ArrayOfDictSerializeDataOfStringCertCacheEntry xmlns:xsd=\"http://www.w3.org/2001/XMLSchema\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\">",
    );
    for (key, entry) in entries {
        out.push_str("<DictSerializeDataOfStringCertCacheEntry><Data>");
        out.push_str("<Valid>");
        out.push_str(if entry.valid { "true" } else { "false" });
        out.push_str("</Valid><CertData>");
        out.push_str(&base64_encode(&entry.cert_data));
        out.push_str("</CertData></Data><Key>");
        out.push_str(&xml_escape(key));
        out.push_str("</Key></DictSerializeDataOfStringCertCacheEntry>");
    }
    out.push_str("</ArrayOfDictSerializeDataOfStringCertCacheEntry>");
    out
}

/// `SerializationTools.DeserializeDictionary<string, CertCacheEntry>`.
/// `None` values (incomplete entries) are dropped after load.
pub fn deserialize_cert_cache(xml: &str) -> Result<BTreeMap<String, CertCacheEntry>, String> {
    use quick_xml::events::Event;
    use quick_xml::Reader;

    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(false);
    let mut result: BTreeMap<String, CertCacheEntry> = BTreeMap::new();
    let mut saw_root = false;
    let mut in_entry = false;
    let mut text_acc = String::new();
    let mut current: Option<&'static str> = None;
    let mut valid: Option<bool> = None;
    let mut cert_data: Option<Option<Vec<u8>>> = None;
    let mut key: Option<String> = None;

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let name = e.name();
                let name = name.as_ref();
                match name {
                    "ArrayOfDictSerializeDataOfStringCertCacheEntry" => saw_root = true,
                    "DictSerializeDataOfStringCertCacheEntry" => {
                        in_entry = true;
                        valid = None;
                        cert_data = None;
                        key = None;
                        current = None;
                    }
                    "Valid" if in_entry => {
                        current = Some("Valid");
                        text_acc.clear();
                    }
                    "CertData" if in_entry => {
                        current = Some("CertData");
                        text_acc.clear();
                    }
                    "Key" if in_entry => {
                        current = Some("Key");
                        text_acc.clear();
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(e)) => {
                let name = e.name();
                let name = name.as_ref();
                if in_entry && name == "CertData" {
                    cert_data = Some(None);
                } else if in_entry && name == "Key" {
                    key = Some(String::new());
                }
            }
            Ok(Event::Text(t)) => {
                if current.is_some() {
                    text_acc.push_str(t.as_ref());
                }
            }
            Ok(Event::CData(t)) => {
                if current.is_some() {
                    text_acc.push_str(t.as_ref());
                }
            }
            Ok(Event::GeneralRef(r)) => {
                if current.is_some() {
                    if let Ok(Some(ch)) = r.resolve_char_ref() {
                        text_acc.push(ch);
                    } else {
                        let name = r.as_ref();
                        text_acc.push_str(match name {
                            "amp" => "&",
                            "lt" => "<",
                            "gt" => ">",
                            "quot" => "\"",
                            "apos" => "'",
                            _ => "",
                        });
                    }
                }
            }
            Ok(Event::End(e)) => {
                let name = e.name();
                let name = name.as_ref();
                match name {
                    "Valid" if in_entry => {
                        valid = Some(text_acc.trim() == "true");
                        current = None;
                    }
                    "CertData" if in_entry => {
                        let decoded = if text_acc.is_empty() {
                            None
                        } else {
                            base64_decode(&text_acc)
                        };
                        cert_data = Some(decoded);
                        current = None;
                    }
                    "Key" if in_entry => {
                        key = Some(text_acc.clone());
                        current = None;
                    }
                    "DictSerializeDataOfStringCertCacheEntry" => {
                        in_entry = false;
                        current = None;
                        if let (Some(k), Some(Some(bytes))) = (key.take(), cert_data.take()) {
                            result.insert(
                                k,
                                CertCacheEntry {
                                    valid: valid.unwrap_or(false),
                                    cert_data: bytes,
                                },
                            );
                        }
                    }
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
    Ok(result)
}

/// C# `CertificateCache`.
pub struct CertificateCache {
    cache_filename: PathBuf,
    dictionary_cache: Mutex<Option<BTreeMap<String, CertCacheEntry>>>,
}

impl CertificateCache {
    pub fn new(cache_filename: impl Into<PathBuf>) -> Self {
        Self {
            cache_filename: cache_filename.into(),
            dictionary_cache: Mutex::new(None),
        }
    }

    pub fn cache_filename(&self) -> &Path {
        &self.cache_filename
    }

    pub fn load_certificate_cache(&self) {
        let mut guard = self.dictionary_cache.lock().unwrap_or_else(|e| e.into_inner());
        *guard = None;
        if self.cache_filename.exists() {
            match fs::read_to_string(&self.cache_filename)
                .map_err(|e| e.to_string())
                .and_then(|xml| deserialize_cert_cache(&xml))
            {
                Ok(entries) => *guard = Some(entries),
                Err(e) => {
                    println!("{e}");
                    drop(guard);
                    self.clear_chache();
                }
            }
        }
    }

    pub fn save_certificate_cache(&self) {
        let guard = self.dictionary_cache.lock().unwrap_or_else(|e| e.into_inner());
        let Some(entries) = guard.as_ref() else {
            drop(guard);
            self.clear_chache();
            return;
        };
        if entries.is_empty() {
            drop(guard);
            self.clear_chache();
            return;
        }
        let xml = serialize_cert_cache(entries);
        if let Err(e) = fs::write(&self.cache_filename, xml) {
            println!("{e}");
            drop(guard);
            self.clear_chache();
        }
    }

    pub fn clear_chache(&self) {
        {
            let mut guard = self.dictionary_cache.lock().unwrap_or_else(|e| e.into_inner());
            *guard = None;
        }
        if fs::remove_file(&self.cache_filename).is_err() {
            std::thread::sleep(std::time::Duration::from_millis(50));
            let _ = fs::remove_file(&self.cache_filename);
        }
    }

    pub fn set_item(&self, id: &str, cert_data: Vec<u8>, verified: bool) {
        if id.is_empty() {
            return;
        }
        let mut guard = self.dictionary_cache.lock().unwrap_or_else(|e| e.into_inner());
        if guard.is_none() {
            *guard = Some(BTreeMap::new());
        }
        if let Some(map) = guard.as_mut() {
            map.insert(
                id.to_string(),
                CertCacheEntry {
                    valid: verified,
                    cert_data,
                },
            );
        }
    }

    pub fn try_get_cached_item(&self, id: &str) -> Option<CertCacheEntry> {
        if id.is_empty() {
            return None;
        }
        let guard = self.dictionary_cache.lock().unwrap_or_else(|e| e.into_inner());
        guard.as_ref()?.get(id).cloned()
    }
}

// --- UninstallerListConfigurator (pure parts) ------------------------------

/// The filtering condition edited by the filter box.
#[derive(Debug, Clone)]
pub struct FilteringState {
    pub condition: FilterCondition,
    pub filtering_override: Option<Filter>,
}

impl Default for FilteringState {
    fn default() -> Self {
        let mut condition = FilterCondition::default();
        condition.filter_text.clear();
        Self {
            condition,
            filtering_override: None,
        }
    }
}

impl FilteringState {
    /// `GenerateEquivalentFilter`.
    pub fn generate_equivalent_filter(&self, settings: &ListSettings) -> Vec<Filter> {
        let mut results = Vec::new();
        if self.condition.filter_text.is_empty() {
            let mut cond = FilterCondition::new(
                Some("!"),
                ComparisonMethod::Equals,
                Some("IsOrphaned"),
            );
            cond.invert_results = true;
            results.push(Filter::with_conditions(
                Some("Include all"),
                false,
                vec![cond],
            ));
        } else {
            results.push(Filter::with_conditions(
                Some(&self.condition.filter_text),
                false,
                vec![self.condition.clone_condition()],
            ));
        }

        let cond = |text: &str, method: ComparisonMethod, target: &str| {
            FilterCondition::new(Some(text), method, Some(target))
        };

        if settings.filter_hide_microsoft {
            results.push(Filter::with_conditions(
                Some("Published by Microsoft"),
                true,
                vec![cond(
                    "Microsoft",
                    ComparisonMethod::Contains,
                    "Publisher",
                )],
            ));
        }
        if !settings.filter_show_store_apps {
            results.push(Filter::with_conditions(
                Some("Store Apps"),
                true,
                vec![cond(
                    "StoreApp",
                    ComparisonMethod::Equals,
                    "UninstallerKind",
                )],
            ));
        }
        if !settings.filter_show_win_features {
            results.push(Filter::with_conditions(
                Some("Windows Features"),
                true,
                vec![cond(
                    "WindowsFeature",
                    ComparisonMethod::Equals,
                    "UninstallerKind",
                )],
            ));
        }
        if !settings.advanced_display_orphans {
            results.push(Filter::with_conditions(
                Some("Orphaned apps"),
                true,
                vec![cond("True", ComparisonMethod::Equals, "IsOrphaned")],
            ));
        }
        if !settings.filter_show_protected {
            results.push(Filter::with_conditions(
                Some("Protected apps"),
                true,
                vec![cond("True", ComparisonMethod::Equals, "IsProtected")],
            ));
        }
        if !settings.filter_show_system_components {
            results.push(Filter::with_conditions(
                Some("System Components"),
                true,
                vec![cond("True", ComparisonMethod::Equals, "SystemComponent")],
            ));
        }
        if !settings.filter_show_updates {
            results.push(Filter::with_conditions(
                Some("Updates"),
                true,
                vec![cond("True", ComparisonMethod::Equals, "IsUpdate")],
            ));
        }
        if !settings.filter_show_tweaks {
            results.push(Filter::with_conditions(
                Some("Tweaks"),
                true,
                vec![cond("True", ComparisonMethod::Equals, "IsScriptTweak")],
            ));
        }
        results
    }

    /// `ListViewFilter`.
    pub fn list_view_filter(
        &self,
        entry: &ApplicationUninstallerEntry,
        settings: &ListSettings,
    ) -> bool {
        if let Some(override_filter) = &self.filtering_override {
            return override_filter.test_entry(entry) == Some(true);
        }
        if settings.filter_hide_microsoft {
            if let Some(publisher) = &entry.publisher {
                if !publisher.is_empty() && publisher.contains("Microsoft") {
                    return false;
                }
            }
        }
        if !settings.filter_show_store_apps && entry.uninstaller_kind == UninstallerType::StoreApp {
            return false;
        }
        if !settings.filter_show_win_features
            && entry.uninstaller_kind == UninstallerType::WindowsFeature
        {
            return false;
        }
        if !settings.advanced_display_orphans && entry.is_orphaned {
            return false;
        }
        if !settings.filter_show_protected && entry.is_protected {
            return false;
        }
        if !settings.filter_show_system_components && entry.system_component {
            return false;
        }
        if !settings.filter_show_updates && entry.is_update {
            return false;
        }
        if !settings.filter_show_tweaks && entry.is_script_tweak() {
            return false;
        }
        if self.condition.filter_text.is_empty() {
            return true;
        }
        self.condition.test_entry(entry) == Some(true)
    }
}

// --- UninstallerListPostProcesser (state machine core) ---------------------

/// `CountingUpdateEventArgs` subset used by the post-processor.
#[derive(Debug, Clone)]
pub struct CountingUpdate {
    pub value: i32,
    pub maximum: i32,
    pub tag: i32,
    pub tagged_entry: Option<usize>,
}

/// Processes queued indices, calling `get_cert(index) -> (cert_data,
/// verified)` only when `test_certificates` is enabled. Mirrors the original
/// queue drain: an empty queue ends with a `(0, 0, 0)` update; each processed
/// item reports `(0, count, 0)` with the entry as tag when a cert was found.
pub fn process_queue_step(
    queue: &mut std::collections::VecDeque<usize>,
    test_certificates: bool,
    mut get_cert: impl FnMut(usize) -> bool,
) -> (Option<CountingUpdate>, bool) {
    let count = queue.len() as i32;
    let target = if count > 0 { queue.pop_front() } else { None };
    if count == 0 {
        return (
            Some(CountingUpdate {
                value: 0,
                maximum: 0,
                tag: 0,
                tagged_entry: None,
            }),
            false,
        );
    }
    let mut send_tag = true;
    if test_certificates {
        if let Some(index) = target {
            send_tag = get_cert(index);
        }
    }
    let update = CountingUpdate {
        value: 0,
        maximum: count,
        tag: if send_tag { 1 } else { 0 },
        tagged_entry: if send_tag { target } else { None },
    };
    (Some(update), true)
}

/// Flush rule from `OnUninstallerPostprocessingProgressUpdate`: flush when
/// `value == maximum` or pending count is a multiple of 35.
pub fn should_flush_updates(value: i32, maximum: i32, pending_count: usize) -> bool {
    value == maximum || pending_count % 35 == 0
}

// --- UninstallerListViewUpdater (pure helpers) -----------------------------

/// `SelectItemFromKeystroke`: first filtered entry whose `DisplayName` starts
/// with the key (invariant, case-insensitive). Returns the index.
pub fn select_item_from_keystroke(
    entries: &[ApplicationUninstallerEntry],
    index_map: &[usize],
    key_name: &str,
) -> Option<usize> {
    let needle = key_name.to_lowercase();
    index_map.iter().copied().find(|&i| {
        let name = entries[i].display_name();
        name.to_lowercase().starts_with(&needle)
    })
}

/// `FilteredUninstallers` default size helper (`GetFilteredSize`).
pub fn sum_sizes<'a>(entries: impl Iterator<Item = &'a ApplicationUninstallerEntry>) -> FileSize {
    let mut total = FileSize::EMPTY;
    for entry in entries {
        total = total + entry.estimated_size;
    }
    total
}

/// Removes entries matching the installed BCU key (`ListRefreshThread`).
pub fn remove_self_entry(
    entries: &mut Vec<ApplicationUninstallerEntry>,
    installed_registry_key_name: &str,
) {
    if installed_registry_key_name.is_empty() {
        return;
    }
    entries.retain(|x| {
        let name = x.registry_key_name.as_deref().unwrap_or("");
        !path_tools::paths_equal(name, installed_registry_key_name)
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_entry() -> ApplicationUninstallerEntry {
        let mut e = ApplicationUninstallerEntry::default();
        e.set_display_name(Some("Zebra App"));
        e.publisher = Some("Acme Corp".to_string());
        e.display_version = Some("2.4.1".to_string());
        e.uninstaller_kind = UninstallerType::Msiexec;
        e.is_valid = true;
        e.is_registered = true;
        e
    }

    #[test]
    fn colors_match_source() {
        assert_eq!(ApplicationListColors::NORMAL.verified_color, 0xffccffcc);
        assert_eq!(ApplicationListColors::COLOR_BLIND.verified_color, 0xfff6382d);
        let s = ListSettings {
            misc_colorblind: true,
            ..Default::default()
        };
        assert_eq!(colors_for(&s).invalid_color, 0xff5189d3);
    }

    #[test]
    fn certificate_and_integrity_texts() {
        let mut e = sample_entry();
        let settings = ListSettings::default();
        assert_eq!(application_certificate_text(Some(&e), &settings), "Unknown");
        assert_eq!(
            application_certificate_text(None, &settings),
            "Empty"
        );
        let cert_settings = ListSettings {
            advanced_test_certificates: true,
            ..Default::default()
        };
        assert_eq!(
            application_certificate_text(Some(&e), &cert_settings),
            "Not found"
        );
        e.set_certificate_with_validity(Some(vec![1]), Some(true));
        assert_eq!(
            application_certificate_text(Some(&e), &cert_settings),
            "Verified"
        );
        assert_eq!(application_integrity_text_pretty(Some(&e)), "Good");
        e.is_orphaned = true;
        e.is_valid = false;
        assert_eq!(
            application_integrity_text_pretty(Some(&e)),
            "No uninstaller, No registry"
        );
    }

    #[test]
    fn back_colors() {
        let mut e = sample_entry();
        let s = ListSettings::default();
        assert_eq!(application_back_color(&e, &s), None);
        e.is_orphaned = true;
        assert_eq!(
            application_back_color(&e, &s),
            Some(ApplicationListColors::NORMAL.unregistered_color)
        );
        assert_eq!(
            application_treemap_color(&e, &s),
            ApplicationListColors::NORMAL.unregistered_color
        );
        e.is_orphaned = false;
        e.uninstaller_kind = UninstallerType::StoreApp;
        assert_eq!(
            application_treemap_color(&e, &s),
            ApplicationListColors::NORMAL.windows_store_app_color
        );
    }

    #[test]
    fn delegates() {
        let mut e = sample_entry();
        assert_eq!(first_char_group_key(&e), "Z");
        e.set_display_name(Some("  éclair"));
        assert_eq!(first_char_group_key(&e), "E");
        e.set_display_name(Some("   "));
        assert_eq!(first_char_group_key(&e), "Empty");
        assert_eq!(display_version_group_key(&e), "2.x");
        e.display_version = None;
        assert_eq!(display_version_group_key(&e), "Unknown");
        e.display_version = Some("7".to_string());
        assert_eq!(display_version_group_key(&e), "7");
        assert_eq!(column_publisher_group_key(&e), "Acme");
        assert_eq!(column_guid_aspect(&e), "");
        assert_eq!(column_guid_group_key(&e), "GUID found");
        e.bundle_provider_key = [1; 16];
        assert_eq!(column_guid_group_key(&e), "GUID missing");
        assert_eq!(
            column_guid_aspect(&e).len(),
            36
        );
    }

    #[test]
    fn fuzzy_directory() {
        assert_eq!(get_fuzzy_directory(None), "Empty");
        assert_eq!(get_fuzzy_directory(Some("")), "Empty");
        assert_eq!(
            get_fuzzy_directory(Some("msiexec /x {GUID}")),
            "MsiExec"
        );
        assert_eq!(
            get_fuzzy_directory(Some("MsiExec.exe /I{Foo}")),
            "MsiExec"
        );
        let dir = get_fuzzy_directory(Some("\"C:\\Program Files\\App\\unins000.exe\" /S"));
        assert_eq!(dir.to_ascii_lowercase(), "c:\\program files\\");
        assert_eq!(get_fuzzy_directory(Some("no backslash")), "Empty");
    }

    #[test]
    fn cleanup_uninstall_string_strips_assembly_prefix() {
        let asm = "C:\\RCU\\rcu-console.exe";
        let s = "\"C:\\RCU\\rcu-console.exe\\uninstall.exe\" /S";
        assert_eq!(cleanup_uninstall_string(Some(s), asm), "uninstall.exe /S");
        assert_eq!(cleanup_uninstall_string(None, asm), "");
        assert_eq!(cleanup_uninstall_string(Some("\"C:\\x\\a.exe\""), asm), "\"C:\\x\\a.exe\"");
    }

    #[test]
    fn equivalent_filter_all_defaults() {
        let state = FilteringState::default();
        let filters = state.generate_equivalent_filter(&ListSettings::default());
        assert_eq!(filters.len(), 1);
        assert_eq!(filters[0].name, "Include all");
        assert!(!filters[0].exclude);
        assert!(filters[0].comparison_entries[0].invert_results);
        let e = sample_entry();
        assert_eq!(filters[0].test_entry(&e), Some(true));
        // C# quirk: Equals "!" is never true, so InvertResults yields true
        // for every entry, orphaned or not.
        let mut orphan = sample_entry();
        orphan.is_orphaned = true;
        assert_eq!(filters[0].test_entry(&orphan), Some(true));
    }

    #[test]
    fn equivalent_filter_hidden_groups() {
        let state = FilteringState {
            condition: {
                let mut c = FilterCondition::default();
                c.filter_text = "zebra".to_string();
                c.set_target_property_id("DisplayName");
                c
            },
            filtering_override: None,
        };
        let settings = ListSettings {
            filter_hide_microsoft: true,
            filter_show_store_apps: false,
            advanced_display_orphans: false,
            ..Default::default()
        };
        let filters = state.generate_equivalent_filter(&settings);
        assert_eq!(
            filters.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(),
            vec!["zebra", "Published by Microsoft", "Store Apps", "Orphaned apps"]
        );
        assert!(filters[1].exclude);
        let mut ms = sample_entry();
        ms.publisher = Some("Microsoft Corporation".to_string());
        assert!(!state.list_view_filter(&ms, &settings));
        let e = sample_entry();
        assert!(state.list_view_filter(&e, &settings));
        let mut store = sample_entry();
        store.uninstaller_kind = UninstallerType::StoreApp;
        assert!(!state.list_view_filter(&store, &settings));
    }

    #[test]
    fn cert_cache_roundtrip() {
        let dir = std::env::temp_dir().join(format!(
            "bcu_certcache_test_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("certcache.xml");
        let cache = CertificateCache::new(&path);
        assert!(cache.try_get_cached_item("x").is_none());
        cache.set_item("", vec![1, 2], true);
        assert!(cache.try_get_cached_item("").is_none());
        cache.set_item("a&b", vec![0, 1, 2, 3, 254], true);
        cache.set_item("second", vec![9, 8], false);
        cache.save_certificate_cache();
        assert!(path.exists());

        let xml = fs::read_to_string(&path).unwrap();
        assert!(xml.contains("ArrayOfDictSerializeDataOfStringCertCacheEntry"));
        let reloaded = CertificateCache::new(&path);
        reloaded.load_certificate_cache();
        assert_eq!(
            reloaded.try_get_cached_item("a&b"),
            Some(CertCacheEntry {
                valid: true,
                cert_data: vec![0, 1, 2, 3, 254]
            })
        );
        assert_eq!(
            reloaded.try_get_cached_item("second"),
            Some(CertCacheEntry {
                valid: false,
                cert_data: vec![9, 8]
            })
        );
        reloaded.clear_chache();
        assert!(!path.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn base64_vectors() {
        assert_eq!(base64_encode(b""), "");
        assert_eq!(base64_encode(b"f"), "Zg==");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_encode(b"foo"), "Zm9v");
        assert_eq!(base64_decode("Zm9v").unwrap(), b"foo");
        assert_eq!(base64_decode("Zg==").unwrap(), b"f");
        assert!(base64_decode("?!").is_none());
    }

    #[test]
    fn size_unit_title() {
        assert_eq!(size_group_key_to_title(0), "Unknown");
        assert_eq!(size_group_key_to_title(2048), "Megabytes");
        assert_eq!(application_integrity_text(None), vec!["Empty"]);
        assert_eq!(bool_to_yes_no(Some(true)), "Yes");
        assert_eq!(bool_to_yes_no(None), "Unknown");
    }

    #[test]
    fn about_group_key() {
        let mut e = sample_entry();
        assert_eq!(column_about_group_key(&e), "Empty");
        e.about_url = Some("https://www.example.com/path".to_string());
        // GetAboutUri strips every "www." because the prefix isn't at index 0.
        assert_eq!(column_about_group_key(&e), "example.com");
    }

    #[test]
    fn keystroke_and_size_sum() {
        let mut e1 = sample_entry();
        e1.estimated_size = FileSize::new(1024);
        e1.registry_key_name = Some("HKCU\\Software\\BCU".to_string());
        let mut e2 = sample_entry();
        e2.set_display_name(Some("Alpha"));
        e2.estimated_size = FileSize::new(2048);
        let entries = vec![e1, e2];
        assert_eq!(
            select_item_from_keystroke(&entries, &[0, 1], "a"),
            Some(1)
        );
        assert_eq!(select_item_from_keystroke(&entries, &[0, 1], "q"), None);
        assert_eq!(sum_sizes(entries.iter()).get_kb_size(false), 3072);
        let mut list = entries.clone();
        remove_self_entry(&mut list, "HKCU\\Software\\BCU");
        assert_eq!(list.len(), 1);
    }

    #[test]
    fn post_process_flush_rule() {
        assert!(should_flush_updates(0, 0, 1));
        assert!(should_flush_updates(0, 5, 35));
        assert!(!should_flush_updates(0, 5, 34));
        let mut q: std::collections::VecDeque<usize> = [1usize, 2].into();
        let (u, alive) = process_queue_step(&mut q, false, |_| true);
        assert!(alive);
        let u = u.unwrap();
        assert_eq!(u.maximum, 2);
        assert_eq!(u.tagged_entry, Some(1));
        let (u, alive) = process_queue_step(&mut q, false, |_| true);
        assert!(alive);
        assert_eq!(u.unwrap().maximum, 1);
    }
}
