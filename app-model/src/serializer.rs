//! Port of `UninstallTools/ApplicationEntrySerializer.cs`.

use kloc_tools::tools::guid_tools;

use crate::entry::ApplicationUninstallerEntry;
use crate::xml;

const XML_DECLARATION: &str = "<?xml version=\"1.0\" encoding=\"utf-8\"?>";
const XML_ROOT: &str = "<ApplicationEntrySerializer xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" xmlns:xsd=\"http://www.w3.org/2001/XMLSchema\">";

/// `ApplicationEntrySerializer.CloneAndSanitizeForXmlExport` + the XML
/// properties whose values are sanitized before serialization.
fn clone_and_sanitize_for_xml_export(item: &ApplicationUninstallerEntry) -> ApplicationUninstallerEntry {
    use kloc_tools::tools::serialization_tools::sanitize_invalid_xml_characters as sanitize;

    let mut clone = item.clone();

    // Properties with a setter that the serializer touches. `DisplayName`
    // resolves through the getter (RawDisplayName or RegistryKeyName) and
    // writes back to RawDisplayName when the sanitized value differs.
    let display_name = clone.display_name();
    let sanitized = sanitize(&display_name);
    if sanitized != display_name {
        clone.set_raw_display_name(Some(&sanitized));
    }

    for slot in [
        &mut clone.about_url,
        &mut clone.comment,
        &mut clone.display_version,
        &mut clone.parent_key_name,
        &mut clone.publisher,
        &mut clone.quiet_uninstall_string,
        &mut clone.registry_key_name,
        &mut clone.registry_path,
        &mut clone.cache_id_override,
    ] {
        if let Some(current) = slot.as_deref() {
            let sanitized = sanitize(current);
            if sanitized != current {
                *slot = Some(sanitized);
            }
        }
    }

    // DisplayIcon / InstallLocation / InstallSource / ModifyPath round-trip
    // through their setters exactly as XmlSerializer's property reflection does.
    if let Some(current) = clone.display_icon().map(str::to_string) {
        let sanitized = sanitize(&current);
        if sanitized != current {
            clone.set_display_icon(Some(&sanitized));
        }
    }
    if let Some(current) = clone.install_location().map(str::to_string) {
        let sanitized = sanitize(&current);
        if sanitized != current {
            clone.set_install_location(Some(&sanitized));
        }
    }
    if let Some(current) = clone.install_source().map(str::to_string) {
        let sanitized = sanitize(&current);
        if sanitized != current {
            clone.set_install_source(Some(&sanitized));
        }
    }
    if let Some(current) = clone.modify_path().map(str::to_string) {
        let sanitized = sanitize(&current);
        if sanitized != current {
            clone.set_modify_path(Some(&sanitized));
        }
    }

    // UninstallerFullFilename/UninstallString round-trips go through the
    // property setters.
    if let Some(full) = clone.uninstaller_full_filename().map(str::to_string) {
        let sanitized = sanitize(&full);
        if sanitized != full {
            clone.set_uninstaller_full_filename(Some(&sanitized));
        }
    }
    if let Some(location) = clone.uninstaller_location().map(str::to_string) {
        let sanitized = sanitize(&location);
        if sanitized != location {
            clone.set_uninstaller_location(Some(&sanitized));
        }
    }
    if let Some(rating) = clone.rating_id() {
        let sanitized = sanitize(&rating);
        if sanitized != rating {
            clone.set_rating_id(Some(&sanitized));
        }
    }
    if let Some(string) = clone.uninstall_string_opt().map(str::to_string) {
        let sanitized = sanitize(&string);
        if sanitized != string {
            clone.set_uninstall_string(Some(&sanitized));
        }
    }

    clone
}

/// `SerializeApplicationEntries(string filename, items)`.
pub fn serialize_application_entries_to_file(
    filename: &str,
    items: &[ApplicationUninstallerEntry],
) -> Result<(), String> {
    let xml = serialize_application_entries_to_xml(items);
    std::fs::write(filename, xml.as_bytes()).map_err(|e| e.to_string())
}

/// `SerializeApplicationEntriesToXml(items)`.
pub fn serialize_application_entries_to_xml(items: &[ApplicationUninstallerEntry]) -> String {
    let sanitized: Vec<ApplicationUninstallerEntry> = items
        .iter()
        .map(clone_and_sanitize_for_xml_export)
        .collect();

    let mut out = String::new();
    out.push_str(XML_DECLARATION);
    out.push_str("\r\n");
    out.push_str(XML_ROOT);
    out.push_str("\r\n");
    if sanitized.is_empty() {
        out.push_str("  <Items />\r\n");
        out.push_str("</ApplicationEntrySerializer>");
        return out;
    }
    out.push_str("  <Items>\r\n");
    for item in &sanitized {
        serialize_entry_xml(&mut out, item);
    }
    out.push_str("  </Items>\r\n");
    out.push_str("</ApplicationEntrySerializer>");
    out
}

fn push_opt(out: &mut String, indent: usize, name: &str, value: Option<&str>) {
    if let Some(v) = value {
        xml::push_element(out, indent, name, v);
    }
}

fn push_bool(out: &mut String, indent: usize, name: &str, value: bool) {
    xml::push_element(out, indent, name, if value { "true" } else { "false" });
}

fn serialize_entry_xml(out: &mut String, e: &ApplicationUninstallerEntry) {
    const I: usize = 6;
    out.push_str("    <ApplicationUninstallerEntry>\r\n");
    push_opt(out, I, "CacheIdOverride", e.cache_id_override.as_deref());
    xml::push_element(out, I, "DisplayName", &e.display_name());
    push_opt(out, I, "AboutUrl", e.about_url.as_deref());
    xml::push_element(
        out,
        I,
        "BundleProviderKey",
        &guid_tools::format_guid(&e.bundle_provider_key),
    );
    push_opt(out, I, "Comment", e.comment.as_deref());
    push_opt(out, I, "DisplayIcon", e.display_icon());
    push_opt(out, I, "DisplayVersion", e.display_version.as_deref());
    xml::push_element_raw(out, I, "EstimatedSize", &e.estimated_size.size_in_kb_raw().to_string());
    xml::push_element_raw(out, I, "InstallDate", &e.install_date.format_xml());
    push_opt(out, I, "InstallLocation", e.install_location());
    push_opt(out, I, "InstallSource", e.install_source());
    xml::push_element(out, I, "Is64Bit", e.is64_bit.localised_name());
    push_bool(out, I, "IsProtected", e.is_protected);
    push_bool(out, I, "IsRegistered", e.is_registered);
    push_bool(out, I, "IsOrphaned", e.is_orphaned);
    push_bool(out, I, "IsUpdate", e.is_update);
    push_bool(out, I, "IsValid", e.is_valid);
    push_bool(out, I, "IsWebBrowser", e.is_web_browser);
    push_opt(out, I, "ModifyPath", e.modify_path());
    push_opt(out, I, "ParentKeyName", e.parent_key_name.as_deref());
    push_opt(out, I, "Publisher", e.publisher.as_deref());
    push_opt(out, I, "QuietUninstallString", e.quiet_uninstall_string.as_deref());
    push_opt(out, I, "RatingId", e.rating_id().as_deref());
    push_opt(out, I, "RegistryKeyName", e.registry_key_name.as_deref());
    push_opt(out, I, "RegistryPath", e.registry_path.as_deref());
    push_bool(out, I, "SystemComponent", e.system_component);
    push_opt(out, I, "UninstallerFullFilename", e.uninstaller_full_filename());
    xml::push_element(out, I, "UninstallerKind", e.uninstaller_kind.as_str());
    push_opt(out, I, "UninstallerLocation", e.uninstaller_location());
    push_opt(out, I, "UninstallString", e.uninstall_string_opt());
    out.push_str("    </ApplicationUninstallerEntry>\r\n");
}

/// `SerializeApplicationEntriesToJson(string filename, items)`.
/// UTF-8 without BOM.
pub fn serialize_application_entries_to_json_file(
    filename: &str,
    items: &[ApplicationUninstallerEntry],
) -> Result<(), String> {
    let json = serialize_application_entries_to_json(items);
    std::fs::write(filename, json.as_bytes()).map_err(|e| e.to_string())
}

/// `SerializeApplicationEntriesToJson(items)`: reproduces
/// `System.Text.Json` with `WriteIndented = true` (two-space indent, CRLF).
pub fn serialize_application_entries_to_json(items: &[ApplicationUninstallerEntry]) -> String {
    let mut out = String::new();
    if items.is_empty() {
        out.push_str("[]");
        return out;
    }
    out.push_str("[\r\n");
    for (i, e) in items.iter().enumerate() {
        out.push_str("  {\r\n");
        let mut fields: Vec<(&str, String)> = Vec::with_capacity(26);
        fields.push(("DisplayName", json_string(&e.display_name())));
        fields.push(("DisplayVersion", json_opt_string(&e.display_version)));
        fields.push(("Publisher", json_opt_string(&e.publisher)));
        fields.push(("Comment", json_opt_string(&e.comment)));
        fields.push(("AboutUrl", json_opt_string(&e.about_url)));
        fields.push((
            "InstallLocation",
            json_opt_string(&e.install_location().map(str::to_string)),
        ));
        fields.push((
            "InstallSource",
            json_opt_string(&e.install_source().map(str::to_string)),
        ));
        fields.push((
            "InstallDate",
            if e.install_date.is_min_value() {
                "null".to_string()
            } else {
                json_string(&e.install_date.format_iso_date())
            },
        ));
        fields.push((
            "EstimatedSizeKb",
            e.estimated_size.get_kb_size(false).to_string(),
        ));
        fields.push((
            "UninstallString",
            json_opt_string(&e.uninstall_string_opt().map(str::to_string)),
        ));
        fields.push((
            "QuietUninstallString",
            json_opt_string(&e.quiet_uninstall_string),
        ));
        fields.push(("UninstallerKind", json_string(e.uninstaller_kind.as_str())));
        fields.push((
            "UninstallerLocation",
            json_opt_string(&e.uninstaller_location().map(str::to_string)),
        ));
        fields.push(("Is64Bit", json_string(e.is64_bit.localised_name())));
        fields.push(("IsProtected", e.is_protected.to_string()));
        fields.push(("IsRegistered", e.is_registered.to_string()));
        fields.push(("IsOrphaned", e.is_orphaned.to_string()));
        fields.push(("IsUpdate", e.is_update.to_string()));
        fields.push(("IsValid", e.is_valid.to_string()));
        fields.push(("IsWebBrowser", e.is_web_browser.to_string()));
        fields.push(("SystemComponent", e.system_component.to_string()));
        fields.push(("RegistryKeyName", json_opt_string(&e.registry_key_name)));
        fields.push(("RegistryPath", json_opt_string(&e.registry_path)));
        fields.push(("ParentKeyName", json_opt_string(&e.parent_key_name)));
        fields.push((
            "BundleProviderKey",
            if e.bundle_provider_key == guid_tools::EMPTY {
                "null".to_string()
            } else {
                json_string(&guid_tools::format_guid(&e.bundle_provider_key))
            },
        ));
        fields.push(("QuietUninstallPossible", e.quiet_uninstall_possible().to_string()));
        fields.push(("UninstallPossible", e.uninstall_possible().to_string()));

        for (idx, (name, value)) in fields.iter().enumerate() {
            out.push_str("    \"");
            out.push_str(name);
            out.push_str("\": ");
            out.push_str(value);
            if idx + 1 < fields.len() {
                out.push(',');
            }
            out.push_str("\r\n");
        }
        out.push_str("  }");
        if i + 1 < items.len() {
            out.push(',');
        }
        out.push_str("\r\n");
    }
    out.push(']');
    out
}

fn json_opt_string(value: &Option<String>) -> String {
    match value {
        Some(v) => json_string(v),
        None => "null".to_string(),
    }
}

/// `System.Text.Json` default JavaScriptEncoder escaping for a JSON string.
pub fn json_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for c in value.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\u{0008}' => out.push_str("\\b"),
            '\u{000C}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04X}", c as u32));
            }
            '"' | '&' | '\'' | '+' | '<' | '>' | '`' => {
                out.push_str(&format!("\\u{:04X}", c as u32));
            }
            c if (c as u32) < 0x7F => out.push(c),
            c => {
                let cp = c as u32;
                if cp <= 0xFFFF {
                    out.push_str(&format!("\\u{cp:04X}"));
                } else {
                    let v = cp - 0x10000;
                    let hi = 0xD800 + (v >> 10);
                    let lo = 0xDC00 + (v & 0x3FF);
                    out.push_str(&format!("\\u{hi:04X}\\u{lo:04X}"));
                }
            }
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::uninstaller_type::UninstallerType;

    fn sample() -> ApplicationUninstallerEntry {
        let mut e = ApplicationUninstallerEntry::new();
        e.cache_id_override = Some("cache-override".to_string());
        e.set_display_name(Some("Café <App> + \"quoted\" 'x' & \\ slash"));
        e.about_url = Some("https://example.com".to_string());
        e.bundle_provider_key =
            guid_tools::parse_guid("12345678-1234-1234-1234-123456789012").unwrap();
        e.set_display_icon(Some("C:\\Program Files\\App\\app.exe"));
        e.display_version = Some("1.2.3".to_string());
        e.estimated_size = kloc_tools::io::file_size::FileSize::new(12345);
        e.install_date = crate::date_time::DateTimeValue::new(2024, 5, 6, 7, 8, 9);
        e.set_install_location(Some("C:\\Program Files\\App"));
        e.set_install_source(Some("D:\\setup"));
        e.is64_bit = kloc_tools::tools::machine_type::MachineType::X64;
        e.is_protected = true;
        e.is_registered = true;
        e.is_valid = true;
        e.set_modify_path(Some("C:\\modify.exe"));
        e.parent_key_name = Some("Parent".to_string());
        e.publisher = Some("Acme Corp".to_string());
        e.quiet_uninstall_string = Some("C:\\Program Files\\App\\uninst.exe /S".to_string());
        e.registry_key_name = Some("AppKey".to_string());
        e.registry_path = Some(
            "HKEY_LOCAL_MACHINE\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\AppKey"
                .to_string(),
        );
        e.system_component = true;
        e.set_uninstall_string(Some("\"C:\\Program Files\\App\\uninst.exe\" /S"));
        e.uninstaller_kind = UninstallerType::Nsis;
        e
    }

    #[test]
    fn xml_empty() {
        let expected = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\r\n<ApplicationEntrySerializer xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" xmlns:xsd=\"http://www.w3.org/2001/XMLSchema\">\r\n  <Items />\r\n</ApplicationEntrySerializer>";
        assert_eq!(serialize_application_entries_to_xml(&[]), expected);
    }

    #[test]
    fn json_empty() {
        assert_eq!(serialize_application_entries_to_json(&[]), "[]");
    }

    #[test]
    fn xml_full_sample_matches_probe() {
        let e = sample();
        let xml = serialize_application_entries_to_xml(&[e]);
        let expected = "\
<?xml version=\"1.0\" encoding=\"utf-8\"?>\r
<ApplicationEntrySerializer xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" xmlns:xsd=\"http://www.w3.org/2001/XMLSchema\">\r
  <Items>\r
    <ApplicationUninstallerEntry>\r
      <CacheIdOverride>cache-override</CacheIdOverride>\r
      <DisplayName>Café &lt;App&gt; + \"quoted\" 'x' &amp; \\ slash</DisplayName>\r
      <AboutUrl>https://example.com</AboutUrl>\r
      <BundleProviderKey>12345678-1234-1234-1234-123456789012</BundleProviderKey>\r
      <DisplayIcon>C:\\Program Files\\App\\app.exe</DisplayIcon>\r
      <DisplayVersion>1.2.3</DisplayVersion>\r
      <EstimatedSize>12345</EstimatedSize>\r
      <InstallDate>2024-05-06T07:08:09</InstallDate>\r
      <InstallLocation>C:\\Program Files\\App</InstallLocation>\r
      <InstallSource>D:\\setup</InstallSource>\r
      <Is64Bit>X64</Is64Bit>\r
      <IsProtected>true</IsProtected>\r
      <IsRegistered>true</IsRegistered>\r
      <IsOrphaned>false</IsOrphaned>\r
      <IsUpdate>false</IsUpdate>\r
      <IsValid>true</IsValid>\r
      <IsWebBrowser>false</IsWebBrowser>\r
      <ModifyPath>C:\\modify.exe</ModifyPath>\r
      <ParentKeyName>Parent</ParentKeyName>\r
      <Publisher>Acme Corp</Publisher>\r
      <QuietUninstallString>C:\\Program Files\\App\\uninst.exe /S</QuietUninstallString>\r
      <RatingId>AppKey</RatingId>\r
      <RegistryKeyName>AppKey</RegistryKeyName>\r
      <RegistryPath>HKEY_LOCAL_MACHINE\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\AppKey</RegistryPath>\r
      <SystemComponent>true</SystemComponent>\r
      <UninstallerFullFilename>C:\\Program Files\\App\\uninst.exe</UninstallerFullFilename>\r
      <UninstallerKind>Nsis</UninstallerKind>\r
      <UninstallerLocation>C:\\Program Files\\App</UninstallerLocation>\r
      <UninstallString>\"C:\\Program Files\\App\\uninst.exe\" /S</UninstallString>\r
    </ApplicationUninstallerEntry>\r
  </Items>\r
</ApplicationEntrySerializer>";
        assert_eq!(xml, expected);
    }

    #[test]
    fn json_sample_matches_probe_escaping() {
        let e = sample();
        let json = serialize_application_entries_to_json(&[e]);
        assert!(json.starts_with("[\r\n  {\r\n    \"DisplayName\": \"Caf\\u00E9 \\u003CApp\\u003E \\u002B \\u0022quoted\\u0022 \\u0027x\\u0027 \\u0026 \\\\ slash\",\r\n"));
        assert!(json.contains("    \"DisplayVersion\": \"1.2.3\",\r\n"));
        assert!(json.contains("    \"Comment\": null,\r\n"));
        assert!(json.contains("    \"InstallDate\": \"2024-05-06\",\r\n"));
        assert!(json.contains("    \"EstimatedSizeKb\": 12345,\r\n"));
        assert!(json.contains("    \"UninstallString\": \"\\u0022C:\\\\Program Files\\\\App\\\\uninst.exe\\u0022 /S\",\r\n"));
        assert!(json.contains("    \"BundleProviderKey\": \"12345678-1234-1234-1234-123456789012\",\r\n"));
        assert!(json.contains("    \"QuietUninstallPossible\": true,\r\n"));
        assert!(json.contains("    \"UninstallPossible\": true\r\n  }\r\n]"));
        assert!(!json.ends_with('\n'));
    }

    #[test]
    fn json_ascii_and_control_tables() {
        let e = ApplicationUninstallerEntry::new();
        let json = serialize_application_entries_to_json(&[e.clone()]);
        assert!(json.contains("\"DisplayName\": \"\","));
        assert!(json.contains("\"InstallDate\": null,"));
        assert!(json.contains("\"BundleProviderKey\": null,"));
        assert_eq!(json_string(" !\"#$%&'()*+,-./:;<=>?@[\\]^_`{|}~"),
            "\" !\\u0022#$%\\u0026\\u0027()*\\u002B,-./:;\\u003C=\\u003E?@[\\\\]^_\\u0060{|}~\"");
        assert_eq!(json_string("\u{1}\u{2}\u{8}\u{c}\n\r\t\u{b}\u{1f}/"),
            "\"\\u0001\\u0002\\b\\f\\n\\r\\t\\u000B\\u001F/\"");
        assert_eq!(json_string("Café — \u{a0} \u{2028} \u{7f} \u{0} 😀"),
            "\"Caf\\u00E9 \\u2014 \\u00A0 \\u2028 \\u007F \\u0000 \\uD83D\\uDE00\"");
    }

    #[test]
    fn xml_sanitizes_invalid_chars() {
        let mut e = ApplicationUninstallerEntry::new();
        e.set_display_name(Some("A\u{1}B"));
        e.comment = Some("C\u{1}D".to_string());
        e.registry_key_name = Some("Key".to_string());
        let xml = serialize_application_entries_to_xml(&[e]);
        assert!(xml.contains("<DisplayName>AB</DisplayName>"));
        assert!(xml.contains("<Comment>CD</Comment>"));
        assert!(xml.contains("<RatingId>Key</RatingId>"));
        // Original entry not mutated.
        let original = ApplicationUninstallerEntry::new();
        assert_eq!(original.display_name(), "");
    }
}
