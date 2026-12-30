//! Port of `UninstallTools/Factory/ApplicationUninstallerFactoryCache.cs`.
//!
//! The cache round-trips a `List<CacheEntry>` through XML. `ApplicationUninstallerEntry`
//! is serialized with the same property set as `ApplicationEntrySerializer` but
//! without the outer wrapper, matching .NET's `XmlSerializer` for
//! `List<CacheEntry>` where `CacheEntry.Entry` is the element.

use std::collections::HashMap;
use std::sync::Mutex;

use app_model::entry::ApplicationUninstallerEntry;
use app_model::icon::IconBitmap;
use app_model::uninstaller_type::UninstallerType;
use kloc_tools::io::file_size::FileSize;
use kloc_tools::tools::guid_tools;
use kloc_tools::tools::machine_type::MachineType;
use quick_xml::events::Event;
use quick_xml::Reader;

/// `ApplicationUninstallerFactoryCache`.
pub struct ApplicationUninstallerFactoryCache {
    filename: String,
    cache: Mutex<HashMap<String, ApplicationUninstallerEntry>>,
    serialize_icons: bool,
}

impl ApplicationUninstallerFactoryCache {
    pub fn new(filename: &str) -> Self {
        Self {
            filename: filename.to_string(),
            cache: Mutex::new(HashMap::new()),
            serialize_icons: false,
        }
    }

    pub fn filename(&self) -> &str {
        &self.filename
    }

    pub fn set_filename(&mut self, filename: &str) {
        self.filename = filename.to_string();
    }

    pub fn serialize_icons(&self) -> bool {
        self.serialize_icons
    }

    pub fn set_serialize_icons(&mut self, value: bool) {
        self.serialize_icons = value;
    }

    /// `TryGetCachedItem(ApplicationUninstallerEntry notCachedEntry)`.
    pub fn try_get_cached_item(
        &self,
        not_cached_entry: &ApplicationUninstallerEntry,
    ) -> Option<ApplicationUninstallerEntry> {
        let id = not_cached_entry.get_cache_id();
        let id = id?;
        if id.is_empty() {
            return None;
        }
        let guard = self.cache.lock().ok()?;
        guard.get(&id).cloned()
    }

    /// `TryCacheItem(ApplicationUninstallerEntry item)`.
    pub fn try_cache_item(&self, item: &ApplicationUninstallerEntry) {
        let Some(id) = item.get_cache_id() else {
            return;
        };
        if id.is_empty() {
            return;
        }
        if let Ok(mut guard) = self.cache.lock() {
            guard.insert(id, item.clone());
        }
    }

    /// `Read()`.
    pub fn read(&mut self) {
        match read_cache_xml(&self.filename) {
            Ok(entries) => {
                if let Ok(mut guard) = self.cache.lock() {
                    guard.clear();
                    // Group by cache id; keep only ids that appear exactly once.
                    let mut groups: HashMap<String, Vec<ApplicationUninstallerEntry>> =
                        HashMap::new();
                    let mut order: Vec<String> = Vec::new();
                    for (entry, icon) in entries {
                        let Some(id) = entry.get_cache_id() else {
                            continue;
                        };
                        if id.is_empty() {
                            continue;
                        }
                        let mut entry = entry;
                        if self.serialize_icons
                            && let Some(bytes) = icon
                            && let Some(decoded) = deserialize_icon(&bytes)
                        {
                            entry.icon_bitmap = Some(decoded);
                        }
                        if !groups.contains_key(&id) {
                            order.push(id.clone());
                        }
                        groups.entry(id).or_default().push(entry);
                    }
                    for id in order {
                        if let Some(mut group) = groups.remove(&id)
                            && group.len() == 1
                        {
                            guard.insert(id, group.remove(0));
                        }
                    }
                }
            }
            Err(e) => {
                println!("Failed to load cache from {} - {e}", self.filename);
                if let Ok(mut guard) = self.cache.lock() {
                    guard.clear();
                }
                let _ = std::fs::remove_file(&self.filename);
            }
        }
    }

    /// `Save()`.
    pub fn save(&self) -> Result<(), String> {
        let guard = self.cache.lock().map_err(|e| e.to_string())?;
        let items: Vec<(&ApplicationUninstallerEntry, Option<Vec<u8>>)> = guard
            .values()
            .map(|entry| {
                let icon = if self.serialize_icons {
                    entry.icon_bitmap.as_ref().map(serialize_icon)
                } else {
                    None
                };
                (entry, icon)
            })
            .collect();
        let xml = serialize_cache_xml(&items);
        std::fs::write(&self.filename, xml.as_bytes()).map_err(|e| e.to_string())
    }

    /// `Delete()`.
    pub fn delete(&self) {
        if let Ok(mut guard) = self.cache.lock() {
            guard.clear();
        }
        if std::fs::remove_file(&self.filename).is_err() {
            std::thread::sleep(std::time::Duration::from_millis(50));
            let _ = std::fs::remove_file(&self.filename);
        }
    }
}

/// Encode `IconBitmap` as a single-image ICO (DIB, 32bpp) so the cache file is
/// self-describing. Only the engine's own `deserialize_icon` reads it.
pub fn serialize_icon(icon: &IconBitmap) -> Vec<u8> {
    let w = icon.width.max(0);
    let h = icon.height.max(0);
    let pixel_bytes = (w as usize) * (h as usize) * 4;
    let pixel_data = if icon.bgra.len() == pixel_bytes {
        icon.bgra.clone()
    } else {
        vec![0u8; pixel_bytes]
    };
    // BITMAPINFOHEADER (40) + pixel data (bottom-up) + AND mask (1bpp padded to 4).
    let mask_row = (((w as usize) + 31) / 32) * 4;
    let mask_bytes = mask_row * (h as usize);
    let dib_size = 40 + pixel_data.len() + mask_bytes;
    let mut out = Vec::with_capacity(6 + 16 + dib_size);
    // ICONDIR
    out.extend_from_slice(&0u16.to_le_bytes()); // reserved
    out.extend_from_slice(&1u16.to_le_bytes()); // type = icon
    out.extend_from_slice(&1u16.to_le_bytes()); // count
    // ICONDIRENTRY
    out.push(if w >= 256 { 0 } else { w as u8 });
    out.push(if h >= 256 { 0 } else { h as u8 });
    out.push(0); // color count
    out.push(0); // reserved
    out.extend_from_slice(&1u16.to_le_bytes()); // planes
    out.extend_from_slice(&32u16.to_le_bytes()); // bit count
    out.extend_from_slice(&(dib_size as u32).to_le_bytes());
    out.extend_from_slice(&22u32.to_le_bytes()); // offset = 6 + 16
    // BITMAPINFOHEADER
    let dib_h = h * 2; // XOR + AND masks
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&w.to_le_bytes());
    out.extend_from_slice(&dib_h.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
    out.extend_from_slice(&((pixel_data.len() + mask_bytes) as u32).to_le_bytes());
    out.extend_from_slice(&0i32.to_le_bytes());
    out.extend_from_slice(&0i32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    // Pixels bottom-up.
    for y in (0..h as usize).rev() {
        let start = y * (w as usize) * 4;
        out.extend_from_slice(&pixel_data[start..start + (w as usize) * 4]);
    }
    out.resize(out.len() + mask_bytes, 0);
    out
}

pub fn deserialize_icon(bytes: &[u8]) -> Option<IconBitmap> {
    if bytes.len() < 6 + 16 + 40 {
        return None;
    }
    if u16::from_le_bytes([bytes[0], bytes[1]]) != 0
        || u16::from_le_bytes([bytes[2], bytes[3]]) != 1
    {
        return None;
    }
    let count = u16::from_le_bytes([bytes[4], bytes[5]]) as usize;
    if count == 0 {
        return None;
    }
    let entry = &bytes[6..22];
    let w = if entry[0] == 0 { 256 } else { entry[0] as i32 };
    let h = if entry[1] == 0 { 256 } else { entry[1] as i32 };
    let image_offset = u32::from_le_bytes([entry[12], entry[13], entry[14], entry[15]]) as usize;
    if bytes.len() < image_offset + 40 {
        return None;
    }
    let dib = &bytes[image_offset..];
    let width = i32::from_le_bytes([dib[4], dib[5], dib[6], dib[7]]);
    let height = i32::from_le_bytes([dib[8], dib[9], dib[10], dib[11]]);
    let bpp = u16::from_le_bytes([dib[14], dib[15]]);
    if bpp != 32 || width != w || height != h * 2 {
        return None;
    }
    let pixel_offset = image_offset + 40;
    let rows = h as usize;
    let row_bytes = (width as usize) * 4;
    let needed = pixel_offset + rows * row_bytes;
    if bytes.len() < needed {
        return None;
    }
    let mut bgra = vec![0u8; rows * row_bytes];
    for y in 0..rows {
        let src = pixel_offset + (rows - 1 - y) * row_bytes;
        bgra[y * row_bytes..(y + 1) * row_bytes]
            .copy_from_slice(&bytes[src..src + row_bytes]);
    }
    Some(IconBitmap {
        width,
        height: h,
        bgra,
    })
}

const CACHE_ROOT_OPEN: &str = "<ArrayOfCacheEntry xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" xmlns:xsd=\"http://www.w3.org/2001/XMLSchema\">";
const CACHE_ROOT_CLOSE: &str = "</ArrayOfCacheEntry>";

fn escape_xml_text(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 8);
    for c in value.chars() {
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

fn push_elem(out: &mut String, indent: usize, name: &str, value: &str) {
    for _ in 0..indent {
        out.push(' ');
    }
    out.push('<');
    out.push_str(name);
    if value.is_empty() {
        out.push_str(" />\r\n");
    } else {
        out.push('>');
        out.push_str(&escape_xml_text(value));
        out.push_str("</");
        out.push_str(name);
        out.push_str(">\r\n");
    }
}

fn push_opt(out: &mut String, indent: usize, name: &str, value: Option<&str>) {
    if let Some(v) = value {
        push_elem(out, indent, name, v);
    }
}

fn serialize_cache_xml(items: &[(&ApplicationUninstallerEntry, Option<Vec<u8>>)]) -> String {
    const I: usize = 8;
    let mut out = String::new();
    out.push_str("<?xml version=\"1.0\" encoding=\"utf-8\"?>\r\n");
    out.push_str(CACHE_ROOT_OPEN);
    out.push_str("\r\n");
    if items.is_empty() {
        out.push_str("  <CacheEntry />\r\n");
        // `List<T>` with zero items serializes no CacheEntry elements; keep the
        // explicit empty list shape.
        out.clear();
        out.push_str("<?xml version=\"1.0\" encoding=\"utf-8\"?>\r\n");
        out.push_str(CACHE_ROOT_OPEN);
        out.push_str("\r\n");
        out.push_str(CACHE_ROOT_CLOSE);
        return out;
    }
    for (entry, icon) in items {
        out.push_str("  <CacheEntry>\r\n");
        out.push_str("    <Entry>\r\n");
        push_opt(&mut out, I, "CacheIdOverride", entry.cache_id_override.as_deref());
        push_elem(&mut out, I, "DisplayName", &entry.display_name());
        push_opt(&mut out, I, "AboutUrl", entry.about_url.as_deref());
        push_elem(
            &mut out,
            I,
            "BundleProviderKey",
            &guid_tools::format_guid(&entry.bundle_provider_key),
        );
        push_opt(&mut out, I, "Comment", entry.comment.as_deref());
        push_opt(&mut out, I, "DisplayIcon", entry.display_icon());
        push_opt(&mut out, I, "DisplayVersion", entry.display_version.as_deref());
        push_elem(
            &mut out,
            I,
            "EstimatedSize",
            &entry.estimated_size.size_in_kb_raw().to_string(),
        );
        push_elem(&mut out, I, "InstallDate", &entry.install_date.format_xml());
        push_opt(&mut out, I, "InstallLocation", entry.install_location());
        push_opt(&mut out, I, "InstallSource", entry.install_source());
        push_elem(&mut out, I, "Is64Bit", entry.is64_bit.localised_name());
        push_elem(&mut out, I, "IsProtected", if entry.is_protected { "true" } else { "false" });
        push_elem(&mut out, I, "IsRegistered", if entry.is_registered { "true" } else { "false" });
        push_elem(&mut out, I, "IsOrphaned", if entry.is_orphaned { "true" } else { "false" });
        push_elem(&mut out, I, "IsUpdate", if entry.is_update { "true" } else { "false" });
        push_elem(&mut out, I, "IsValid", if entry.is_valid { "true" } else { "false" });
        push_elem(&mut out, I, "IsWebBrowser", if entry.is_web_browser { "true" } else { "false" });
        push_opt(&mut out, I, "ModifyPath", entry.modify_path());
        push_opt(&mut out, I, "ParentKeyName", entry.parent_key_name.as_deref());
        push_opt(&mut out, I, "Publisher", entry.publisher.as_deref());
        push_opt(&mut out, I, "QuietUninstallString", entry.quiet_uninstall_string.as_deref());
        push_opt(&mut out, I, "RatingId", entry.rating_id().as_deref());
        push_opt(&mut out, I, "RegistryKeyName", entry.registry_key_name.as_deref());
        push_opt(&mut out, I, "RegistryPath", entry.registry_path.as_deref());
        push_elem(&mut out, I, "SystemComponent", if entry.system_component { "true" } else { "false" });
        push_opt(&mut out, I, "UninstallerFullFilename", entry.uninstaller_full_filename());
        push_elem(&mut out, I, "UninstallerKind", entry.uninstaller_kind.as_str());
        push_opt(&mut out, I, "UninstallerLocation", entry.uninstaller_location());
        push_opt(&mut out, I, "UninstallString", entry.uninstall_string_opt());
        out.push_str("    </Entry>\r\n");
        if let Some(icon) = icon {
            out.push_str("    <Icon>");
            out.push_str(&base64_encode(icon));
            out.push_str("</Icon>\r\n");
        } else {
            out.push_str("    <Icon />\r\n");
        }
        out.push_str("  </CacheEntry>\r\n");
    }
    out.push_str(CACHE_ROOT_CLOSE);
    out
}

fn parse_bool(value: &str) -> bool {
    value.trim().eq_ignore_ascii_case("true") || value.trim() == "1"
}

fn apply_entry_field(entry: &mut ApplicationUninstallerEntry, name: &str, value: &str) {
    match name {
        "CacheIdOverride" => entry.cache_id_override = Some(value.to_string()),
        "DisplayName" | "RawDisplayName" => entry.set_raw_display_name(Some(value)),
        "AboutUrl" => entry.about_url = Some(value.to_string()),
        "BundleProviderKey" => {
            if let Some(g) = guid_tools::guid_try_parse(value) {
                entry.bundle_provider_key = g;
            }
        }
        "Comment" => entry.comment = Some(value.to_string()),
        "DisplayIcon" => entry.set_display_icon(Some(value)),
        "DisplayVersion" => entry.display_version = Some(value.to_string()),
        "EstimatedSize" => {
            if let Ok(kb) = value.trim().parse::<i64>() {
                entry.estimated_size = FileSize::new(kb);
            }
        }
        "InstallDate" => {
            if let Some(dt) = app_model::date_time::DateTimeValue::parse(value) {
                entry.install_date = dt;
            }
        }
        "InstallLocation" => entry.set_install_location(Some(value)),
        "InstallSource" => entry.set_install_source(Some(value)),
        "Is64Bit" => {
            entry.is64_bit = match value.trim().to_ascii_lowercase().as_str() {
                "x64" | "64-bit" | "64 bit" => MachineType::X64,
                "x86" | "32-bit" | "32 bit" => MachineType::X86,
                _ => MachineType::Unknown,
            };
        }
        "IsProtected" => entry.is_protected = parse_bool(value),
        "IsRegistered" => entry.is_registered = parse_bool(value),
        "IsOrphaned" => entry.is_orphaned = parse_bool(value),
        "IsUpdate" => entry.is_update = parse_bool(value),
        "IsValid" => entry.is_valid = parse_bool(value),
        "IsWebBrowser" => entry.is_web_browser = parse_bool(value),
        "ModifyPath" => entry.set_modify_path(Some(value)),
        "ParentKeyName" => entry.parent_key_name = Some(value.to_string()),
        "Publisher" => entry.publisher = Some(value.to_string()),
        "QuietUninstallString" => {
            entry.quiet_uninstall_string = if value.is_empty() {
                None
            } else {
                Some(value.to_string())
            }
        }
        "RatingId" => entry.set_rating_id(Some(value)),
        "RegistryKeyName" => entry.registry_key_name = Some(value.to_string()),
        "RegistryPath" => entry.registry_path = Some(value.to_string()),
        "SystemComponent" => entry.system_component = parse_bool(value),
        "UninstallerFullFilename" => entry.set_uninstaller_full_filename(Some(value)),
        "UninstallerKind" => {
            if let Some(kind) = UninstallerType::parse(value.trim()) {
                entry.uninstaller_kind = kind;
            }
        }
        "UninstallerLocation" => entry.set_uninstaller_location(Some(value)),
        "UninstallString" => entry.set_uninstall_string(Some(value)),
        _ => {}
    }
}

fn read_cache_xml(filename: &str) -> Result<Vec<(ApplicationUninstallerEntry, Option<Vec<u8>>)>, String> {
    let text = std::fs::read_to_string(filename).map_err(|e| e.to_string())?;
    let mut reader = Reader::from_str(&text);
    reader.config_mut().trim_text(false);
    let mut buf = Vec::new();
    let mut result: Vec<(ApplicationUninstallerEntry, Option<Vec<u8>>)> = Vec::new();
    let mut in_entry = false;
    let mut in_icon = false;
    let mut current_entry: Option<ApplicationUninstallerEntry> = None;
    let mut current_icon: Option<String> = None;
    let mut field_name: Option<String> = None;
    let mut field_value = String::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Eof) => break,
            Ok(Event::Start(e)) => {
                let name = e.name().as_ref().to_string();
                let local = name.rsplit(':').next().unwrap_or(&name).to_string();
                match local.as_str() {
                    "Entry" => {
                        in_entry = true;
                        current_entry = Some(ApplicationUninstallerEntry::new());
                    }
                    "Icon" => {
                        in_icon = true;
                        current_icon = Some(String::new());
                    }
                    _ if in_entry => {
                        field_name = Some(local);
                        field_value.clear();
                    }
                    _ => {}
                }
            }
            Ok(Event::Text(t)) => {
                let decoded = quick_xml::escape::unescape(t.as_ref())
                    .map(|s| s.into_owned())
                    .unwrap_or_else(|_| t.as_ref().to_string());
                if in_icon {
                    if let Some(icon) = current_icon.as_mut() {
                        icon.push_str(&decoded);
                    }
                } else if field_name.is_some() {
                    field_value.push_str(&decoded);
                }
            }
            Ok(Event::End(e)) => {
                let name = e.name().as_ref().to_string();
                let local = name.rsplit(':').next().unwrap_or(&name).to_string();
                match local.as_str() {
                    "Entry" => {
                        in_entry = false;
                        field_name = None;
                    }
                    "Icon" => {
                        in_icon = false;
                    }
                    "CacheEntry" => {
                        if let Some(entry) = current_entry.take() {
                            let icon = current_icon
                                .take()
                                .filter(|s| !s.trim().is_empty())
                                .and_then(|s| base64_decode(s.trim()));
                            result.push((entry, icon));
                        }
                        current_icon = None;
                    }
                    _ if in_entry => {
                        if let (Some(entry), Some(field)) = (current_entry.as_mut(), field_name.take())
                        {
                            apply_entry_field(entry, &field, &field_value);
                        }
                        field_value.clear();
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(e)) => {
                let name = e.name().as_ref().to_string();
                let local = name.rsplit(':').next().unwrap_or(&name).to_string();
                if local == "CacheEntry" {
                    // Empty list produced by an empty array; skip.
                }
            }
            Err(e) => return Err(e.to_string()),
            _ => {}
        }
        buf.clear();
    }
    Ok(result)
}

fn base64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((bytes.len() + 2) / 3 * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3f) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((n >> 6) & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(n & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut buffer: u32 = 0;
    let mut bits = 0u32;
    for c in text.bytes() {
        let value = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            b'\r' | b'\n' | b' ' | b'\t' => continue,
            _ => return None,
        } as u32;
        buffer = (buffer << 6) | value;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
            buffer &= (1 << bits) - 1;
        }
    }
    Some(out)
}

/// `UninstallToolsGlobalConfig.UninstallerFactoryCache` static.
static GLOBAL_CACHE: std::sync::OnceLock<std::sync::Mutex<Option<ApplicationUninstallerFactoryCache>>> =
    std::sync::OnceLock::new();

fn global_cache() -> &'static std::sync::Mutex<Option<ApplicationUninstallerFactoryCache>> {
    GLOBAL_CACHE.get_or_init(|| std::sync::Mutex::new(None))
}

/// `ReloadCache()`.
pub fn reload_app_info_cache() {
    let cache_path = app_model::config::UninstallToolsGlobalConfig::app_info_cache_path();
    let mut cache = ApplicationUninstallerFactoryCache::new(cache_path);
    if std::path::Path::new(cache_path).is_file() {
        cache.read();
    }
    if let Ok(mut guard) = global_cache().lock() {
        *guard = Some(cache);
    }
    app_model::config::UninstallToolsGlobalConfig::set_enable_app_info_cache(true);
}

/// `ClearChache()` (the typo is in the original).
pub fn clear_app_info_cache() {
    if let Ok(mut guard) = global_cache().lock() {
        if let Some(cache) = guard.take() {
            cache.delete();
        }
    }
    app_model::config::UninstallToolsGlobalConfig::set_enable_app_info_cache(false);
}

/// `EnableAppInfoCache` setter: reloads when turning on, clears when off.
pub fn set_app_info_cache_enabled(value: bool) {
    if value == app_info_cache_enabled() {
        return;
    }
    if value {
        reload_app_info_cache();
    } else {
        clear_app_info_cache();
    }
}

/// `EnableAppInfoCache` getter.
pub fn app_info_cache_enabled() -> bool {
    global_cache()
        .lock()
        .map(|g| g.is_some())
        .unwrap_or(false)
}

/// Runs `f` against the global cache when enabled.
pub fn with_app_info_cache<R>(f: impl FnOnce(&ApplicationUninstallerFactoryCache) -> R) -> Option<R> {
    let guard = global_cache().lock().ok()?;
    guard.as_ref().map(f)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    static COUNTER: AtomicU32 = AtomicU32::new(0);

    fn temp_file(name: &str) -> String {
        let dir = std::env::temp_dir();
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        dir.join(format!("bcu-cache-{}-{}-{}.xml", std::process::id(), n, name))
            .to_string_lossy()
            .into_owned()
    }

    #[test]
    fn round_trip_save_read_and_dedup() {
        let path = temp_file("rt");
        let cache = ApplicationUninstallerFactoryCache::new(&path);
        let mut a = ApplicationUninstallerEntry::new();
        a.set_raw_display_name(Some("Cached App"));
        a.cache_id_override = Some("id-a".to_string());
        a.estimated_size = FileSize::new(42);
        a.is_valid = true;
        cache.try_cache_item(&a);
        cache.save().unwrap();

        let mut loaded = ApplicationUninstallerFactoryCache::new(&path);
        loaded.read();
        let hit = ApplicationUninstallerFactoryCache::try_get_cached_item;
        let mut probe = ApplicationUninstallerEntry::new();
        probe.cache_id_override = Some("id-a".to_string());
        let got = hit(&loaded, &probe).expect("hit");
        assert_eq!(got.raw_display_name(), Some("Cached App"));
        assert_eq!(got.estimated_size, FileSize::new(42));
        assert!(got.is_valid);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn icon_round_trip() {
        let icon = IconBitmap {
            width: 2,
            height: 2,
            bgra: vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16],
        };
        let bytes = serialize_icon(&icon);
        let back = deserialize_icon(&bytes).unwrap();
        assert_eq!(back, icon);
    }

    #[test]
    fn base64_round_trip() {
        let data: Vec<u8> = (0u8..=255).collect();
        let encoded = base64_encode(&data);
        assert_eq!(base64_decode(&encoded).unwrap(), data);
    }
}
