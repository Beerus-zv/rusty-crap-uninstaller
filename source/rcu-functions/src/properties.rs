//! Port of `Functions/AppPropertiesGatherer.cs`: builds the `(Name, Value)`
//! table rows shown by the Properties window for each tab.

use std::path::Path;

use app_model::date_time::DateTimeValue;
use app_model::entry::ApplicationUninstallerEntry;
use app_model::uninstaller_type::UninstallerType;
use kloc_tools::io::file_size::FileSize;
use kloc_tools::tools::{guid_tools, windows_tools};

use crate::tools::localized_x509::LocalizedX509Certificate2;

pub const TABLE_ERROR: &str = "Error";
pub const TABLE_ERROR_DOESNT_EXIST: &str = "File doesn't exist.";
pub const TABLE_ERROR_MSI: &str =
    "Nothing to display. This application is uninstalled using Windows Installer (MsiExec).";
pub const TABLE_ERROR_NO_CERTIFICATE: &str = "Certificate is missing";
pub const TABLE_ERROR_MISSING_REGISTRY: &str =
    "This application does not have a valid registry entry";
pub const TABLE_ERROR_MISSING_UNINSTALLER: &str =
    "This application does not have a valid uninstaller";
pub const TABLE_NAME: &str = "Name";
pub const TABLE_VALUE: &str = "Value";

/// C# `InfoType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(i32)]
pub enum InfoType {
    #[default]
    Invalid = 0,
    Overview = 1,
    FileInfo = 2,
    Certificate = 3,
    Registry = 4,
}

/// Returns rows sorted by name, `Error` row on failure. Mirrors
/// `GetInfo(entry, infoType)`.
pub fn get_info(entry: &ApplicationUninstallerEntry, info_type: InfoType) -> Vec<(String, String)> {
    match info_type {
        InfoType::Overview => Ok(extract_overview(entry)),
        InfoType::FileInfo => extract_file_info(entry),
        InfoType::Registry => extract_registry_info(entry),
        InfoType::Certificate => extract_certificate_info(entry),
        InfoType::Invalid => {
            Err("Selected tab is invalid or not supported.".to_string())
        }
    }
    .unwrap_or_else(|message| error_row(&message))
}

fn error_row(message: &str) -> Vec<(String, String)> {
    vec![(TABLE_ERROR.to_string(), message.to_string())]
}

/// `UninstallerType` localised names (`UninstallTools/Properties/Localisation.resx`).
pub fn uninstaller_type_localised_name(kind: UninstallerType) -> &'static str {
    match kind {
        UninstallerType::Unknown => "Unknown",
        UninstallerType::Msiexec => "Windows Installer",
        UninstallerType::InnoSetup => "Inno Setup",
        UninstallerType::Steam => "Steam",
        UninstallerType::Nsis => "Nullsoft Scriptable Install System ",
        UninstallerType::InstallShield => "InstallShield",
        UninstallerType::SdbInst => "SDBInst",
        UninstallerType::WindowsFeature => "Windows Feature",
        UninstallerType::WindowsUpdate => "Windows Update",
        UninstallerType::StoreApp => "Windows Store App",
        UninstallerType::SimpleDelete => "Simple Delete",
        UninstallerType::Chocolatey => "Chocolatey",
        UninstallerType::Oculus => "Oculus",
        UninstallerType::PowerShell => "PowerShell script",
    }
}

fn bool_yes_no(v: bool) -> String {
    if v {
        kloc_tools::properties::YES.to_string()
    } else {
        kloc_tools::properties::NO.to_string()
    }
}

/// Approximation of `.NET DateTime.ToString()` (current culture) for the
/// property grid. Uses the short-date pattern plus 12-hour clock.
fn date_time_to_string(value: DateTimeValue) -> String {
    let date = value
        .date()
        .format_short_date(&windows_tools::get_short_date_pattern());
    let total_seconds = value.time_of_day_total_seconds() as i64;
    let hour24 = (total_seconds / 3600) % 24;
    let minute = (total_seconds / 60) % 60;
    let second = total_seconds % 60;
    let suffix = if hour24 < 12 { "AM" } else { "PM" };
    let hour12 = match hour24 % 12 {
        0 => 12,
        h => h,
    };
    format!("{date} {hour12}:{minute:02}:{second:02} {suffix}")
}

fn push_row(rows: &mut Vec<(String, String)>, label: &str, value: Option<String>) {
    if let Some(v) = value {
        if !v.is_empty() {
            rows.push((label.to_string(), v));
        }
    }
}

fn optional_text(value: Option<&str>) -> Option<String> {
    value.map(str::to_string)
}

/// `ExtractOverview`: reflects `ApplicationUninstallerEntry` properties with
/// `[LocalisedName]` in declaration order, then filters like
/// `ConvertPropertiesIntoDataTable`.
fn extract_overview(entry: &ApplicationUninstallerEntry) -> Vec<(String, String)> {
    let mut rows: Vec<(String, String)> = Vec::new();

    push_row(&mut rows, "Display name", Some(entry.display_name()));
    push_row(
        &mut rows,
        "Trimmed display name",
        Some(entry.display_name_trimmed()),
    );
    push_row(
        &mut rows,
        "Trimmed publisher name",
        optional_text(Some(&entry.publisher_trimmed())),
    );
    push_row(
        &mut rows,
        "Quiet uninstall is possible",
        Some(bool_yes_no(entry.quiet_uninstall_possible())),
    );
    push_row(
        &mut rows,
        "Uninstall is possible",
        Some(bool_yes_no(entry.uninstall_possible())),
    );
    push_row(&mut rows, "Webpage", optional_text(entry.about_url.as_deref()));
    if entry.bundle_provider_key != guid_tools::EMPTY {
        push_row(
            &mut rows,
            "Product code",
            Some(guid_tools::format_guid(&entry.bundle_provider_key)),
        );
    }
    push_row(&mut rows, "Comment", optional_text(entry.comment.as_deref()));
    push_row(&mut rows, "Custom Note", optional_text(Some(&entry.custom_note())));
    push_row(
        &mut rows,
        "Displayed icon",
        optional_text(entry.display_icon()),
    );
    push_row(
        &mut rows,
        "Version",
        optional_text(entry.display_version.as_deref()),
    );
    push_row(
        &mut rows,
        "Estimated size",
        Some(entry.estimated_size.to_string()),
    );
    if !entry.install_date.is_min_value() {
        push_row(
            &mut rows,
            "Date of installation",
            Some(date_time_to_string(entry.install_date)),
        );
    }
    push_row(
        &mut rows,
        "Installation location",
        optional_text(entry.install_location()),
    );
    push_row(
        &mut rows,
        "Installation source",
        optional_text(entry.install_source()),
    );
    push_row(
        &mut rows,
        "Is a 64bit application",
        Some(entry.is64_bit.localised_name().to_string()),
    );
    push_row(
        &mut rows,
        "Is protected",
        Some(bool_yes_no(entry.is_protected)),
    );
    push_row(
        &mut rows,
        "Application is registered",
        Some(bool_yes_no(entry.is_registered)),
    );
    push_row(
        &mut rows,
        "Is unregistered",
        Some(bool_yes_no(entry.is_orphaned)),
    );
    push_row(&mut rows, "Is an update", Some(bool_yes_no(entry.is_update)));
    push_row(&mut rows, "Is valid", Some(bool_yes_no(entry.is_valid)));
    push_row(
        &mut rows,
        "Is a web browser",
        Some(bool_yes_no(entry.is_web_browser)),
    );
    push_row(&mut rows, "Modify path", optional_text(entry.modify_path()));
    push_row(
        &mut rows,
        "Parent uninstaller",
        optional_text(entry.parent_key_name.as_deref()),
    );
    push_row(&mut rows, "Publisher name", optional_text(entry.publisher.as_deref()));
    push_row(
        &mut rows,
        "Quiet uninstall string",
        optional_text(entry.quiet_uninstall_string.as_deref()),
    );
    // RatingId has no [LocalisedName] in the original; reflection still lists it.
    push_row(
        &mut rows,
        "RatingId",
        entry.rating_id(),
    );
    push_row(
        &mut rows,
        "Registry key name",
        optional_text(entry.registry_key_name.as_deref()),
    );
    push_row(
        &mut rows,
        "Registry path",
        optional_text(entry.registry_path.as_deref()),
    );
    if !entry.startup_entries.is_empty() {
        let joined = entry
            .startup_entries
            .iter()
            .map(|s| s.to_long_string())
            .collect::<Vec<_>>()
            .join(" | ");
        push_row(&mut rows, "Startup commands", Some(joined));
    }
    push_row(
        &mut rows,
        "Can start automatically",
        Some(bool_yes_no(entry.has_startups())),
    );
    push_row(
        &mut rows,
        "Is a system component",
        Some(bool_yes_no(entry.system_component)),
    );
    push_row(
        &mut rows,
        "Uninstaller file name",
        optional_text(entry.uninstaller_full_filename()),
    );
    push_row(
        &mut rows,
        "Uninstaller type",
        Some(uninstaller_type_localised_name(entry.uninstaller_kind).to_string()),
    );
    push_row(
        &mut rows,
        "Uninstaller location",
        optional_text(entry.uninstaller_location()),
    );
    push_row(
        &mut rows,
        "Uninstall string",
        optional_text(Some(entry.uninstall_string())),
    );

    rows.sort_by(|a, b| a.0.cmp(&b.0));
    rows
}

/// C# `FileAttributes` flag names in ascending bit order.
const FILE_ATTRIBUTE_FLAGS: &[(u32, &str)] = &[
    (0x1, "ReadOnly"),
    (0x2, "Hidden"),
    (0x4, "System"),
    (0x10, "Directory"),
    (0x20, "Archive"),
    (0x40, "Device"),
    (0x80, "Normal"),
    (0x100, "Temporary"),
    (0x200, "SparseFile"),
    (0x400, "ReparsePoint"),
    (0x800, "Compressed"),
    (0x1000, "Offline"),
    (0x2000, "NotContentIndexed"),
    (0x4000, "Encrypted"),
    (0x8000, "IntegrityStream"),
    (0x10000, "Virtual"),
];

fn file_attributes_to_string(flags: u32) -> String {
    if flags == 0 {
        return "0".to_string();
    }
    let mut names: Vec<&str> = FILE_ATTRIBUTE_FLAGS
        .iter()
        .filter(|(bit, _)| flags & bit == *bit)
        .map(|(_, name)| *name)
        .collect();
    // `GetLocalisedName` for [Flags] enums orders the resulting names.
    names.sort_unstable();
    if names.is_empty() {
        flags.to_string()
    } else {
        names.join(", ")
    }
}

fn version_to_string(major: i32, minor: i32, build: i32, private: i32) -> Option<String> {
    if major == 0 && minor == 0 && build == 0 && private == 0 {
        return None;
    }
    let mut parts = vec![major, minor];
    if build >= 0 {
        parts.push(build);
        if private >= 0 {
            parts.push(private);
        }
    }
    Some(
        parts
            .iter()
            .map(|p| p.to_string())
            .collect::<Vec<_>>()
            .join("."),
    )
}

#[cfg(windows)]
fn file_attributes(path: &Path) -> u32 {
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::Storage::FileSystem::GetFileAttributesW;
    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    // SAFETY: `wide` is a NUL-terminated UTF-16 string valid for the call.
    unsafe { GetFileAttributesW(PCWSTR(wide.as_ptr())) }
}

#[cfg(not(windows))]
fn file_attributes(_path: &Path) -> u32 {
    0
}

fn extract_file_info(
    entry: &ApplicationUninstallerEntry,
) -> Result<Vec<(String, String)>, String> {
    let Some(full_name) = entry.uninstaller_full_filename() else {
        return Err(TABLE_ERROR_MISSING_UNINSTALLER.to_string());
    };
    if full_name.is_empty() {
        return Err(TABLE_ERROR_MISSING_UNINSTALLER.to_string());
    }
    if !Path::new(full_name).exists() {
        if entry.uninstaller_kind == UninstallerType::Msiexec {
            return Err(TABLE_ERROR_MSI.to_string());
        }
        return Err(TABLE_ERROR_DOESNT_EXIST.to_string());
    }

    let metadata = std::fs::metadata(full_name).ok();
    let path = Path::new(full_name);
    let full_path = std::fs::canonicalize(path)
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|_| full_name.to_string());
    // `FileInfo.FullName` keeps the path as given (GetFullPath), no symlink
    // resolution; strip the extended-length prefix if canonicalize added one.
    let full_path = full_path
        .strip_prefix("\\\\?\\")
        .map(str::to_string)
        .unwrap_or(full_path);
    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let directory = path
        .parent()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();

    let created = metadata
        .as_ref()
        .and_then(|m| m.created().ok())
        .map(filetime_to_string);
    let accessed = metadata
        .as_ref()
        .and_then(|m| m.accessed().ok())
        .map(filetime_to_string);
    let modified = metadata
        .as_ref()
        .and_then(|m| m.modified().ok())
        .map(filetime_to_string);

    let attrs = file_attributes(path);
    let is_read_only = attrs & 0x1 != 0;
    let length = metadata.as_ref().map(|m| m.len() as i64).unwrap_or(0);

    let version = engine::win::file_version::get_version_info(full_name).ok();

    let mut rows: Vec<(String, String)> = Vec::new();
    push_row(&mut rows, "Creation Time", created);
    push_row(&mut rows, "Last Access Time", accessed);
    push_row(&mut rows, "Last Write Time", modified);
    push_row(
        &mut rows,
        "Attributes",
        Some(file_attributes_to_string(attrs)),
    );
    push_row(&mut rows, "Is read only", Some(bool_yes_no(is_read_only)));
    push_row(&mut rows, "Full Name", Some(full_path));
    push_row(&mut rows, "File Name", Some(file_name));
    push_row(
        &mut rows,
        "Size",
        Some(FileSize::from_bytes(length).to_string()),
    );
    push_row(&mut rows, "Directory", Some(directory));
    push_row(&mut rows, "Exists on drive", Some(bool_yes_no(true)));
    if let Some(v) = &version {
        push_row(&mut rows, "Comment", v.comments.clone());
        push_row(&mut rows, "Company Name", v.company_name.clone());
        push_row(&mut rows, "Description", v.file_description.clone());
        push_row(
            &mut rows,
            "File Version",
            version_to_string(v.file_major, v.file_minor, v.file_build, v.file_private),
        );
        push_row(&mut rows, "Internal Name", v.internal_name.clone());
        push_row(&mut rows, "Language", v.language.clone());
        push_row(&mut rows, "Copyright", v.legal_copyright.clone());
        push_row(&mut rows, "Trademarks", v.legal_trademarks.clone());
        push_row(&mut rows, "Original Filename", v.original_filename.clone());
        push_row(&mut rows, "Product Name", v.product_name.clone());
        push_row(
            &mut rows,
            "Product Version",
            version_to_string(
                v.product_major,
                v.product_minor,
                v.product_build,
                v.product_private,
            ),
        );
    }
    rows.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(rows)
}

fn filetime_to_string(time: std::time::SystemTime) -> String {
    use std::time::UNIX_EPOCH;
    let ticks_since_1601 = match time.duration_since(UNIX_EPOCH) {
        Ok(d) => 116444736000000000u64
            .saturating_add(d.as_secs().saturating_mul(10_000_000))
            .saturating_add((d.subsec_nanos() / 100) as u64),
        Err(_) => 116444736000000000u64,
    };
    let value = DateTimeValue::from_local_filetime(ticks_since_1601);
    date_time_to_string(value)
}

fn extract_certificate_info(
    entry: &ApplicationUninstallerEntry,
) -> Result<Vec<(String, String)>, String> {
    let cert = if entry.certificate_gotten() {
        entry.get_certificate().map(|c| c.to_vec())
    } else {
        engine::infoadders::certificate_getter::try_get_certificate(entry)
    };
    let Some(cert) = cert else {
        return Err(TABLE_ERROR_NO_CERTIFICATE.to_string());
    };
    let localized = LocalizedX509Certificate2::new(&cert);
    let mut rows: Vec<(String, String)> = Vec::new();
    for (label, value) in localized.property_rows() {
        if let Some(v) = value {
            if !v.is_empty() {
                rows.push((label, v));
            }
        }
    }
    rows.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(rows)
}

fn extract_registry_info(
    entry: &ApplicationUninstallerEntry,
) -> Result<Vec<(String, String)>, String> {
    if !entry.is_registered {
        return Err(TABLE_ERROR_MISSING_REGISTRY.to_string());
    }
    let Some(key) = entry.open_reg_key() else {
        return Err(TABLE_ERROR_MISSING_REGISTRY.to_string());
    };
    let mut entries: Vec<(String, String)> = Vec::new();
    for item in key.enum_values().flatten() {
        let name: String = item.0;
        let rendered = match key.get_raw_value(&name) {
            Ok(raw) => raw_value_to_string(&raw),
            Err(_) => String::new(),
        };
        entries.push((name, rendered));
    }
    // Registry rows keep enumeration order in the original.
    Ok(entries)
}

/// `.NET RegistryKey.GetValue` returns: string, int (DWORD), string[]
/// (MultiString), byte[] (Binary); `DataTable.Rows.Add(name, value)` then
/// coerces into the typed string column through `ToString`.
fn raw_value_to_string(raw: &winreg::RegValue) -> String {
    use winreg::enums::*;
    use winreg::types::FromRegValue;
    match raw.vtype {
        REG_SZ | REG_EXPAND_SZ => String::from_reg_value(raw).unwrap_or_default(),
        REG_DWORD => u32::from_reg_value(raw)
            .map(|v| v.to_string())
            .unwrap_or_default(),
        REG_QWORD => u64::from_reg_value(raw)
            .map(|v| v.to_string())
            .unwrap_or_default(),
        REG_MULTI_SZ => Vec::<String>::from_reg_value(raw)
            .map(|_v| "System.String[]".to_string())
            .unwrap_or_default(),
        _ => "System.Byte[]".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overview_has_sorted_labels_and_skips_empty() {
        let mut e = ApplicationUninstallerEntry::default();
        e.set_display_name(Some("Demo App"));
        e.is_valid = true;
        e.is_registered = true;
        e.publisher = Some("Acme Inc".to_string());
        e.estimated_size = FileSize::new(1024);
        let rows = get_info(&e, InfoType::Overview);
        let names: Vec<&str> = rows.iter().map(|(n, _)| n.as_str()).collect();
        // Sorted ascending by name.
        let mut sorted = names.clone();
        sorted.sort();
        assert_eq!(names, sorted);
        assert!(rows.contains(&("Display name".to_string(), "Demo App".to_string())));
        assert!(rows.contains(&("Trimmed publisher name".to_string(), "Acme".to_string())));
        assert!(rows.contains(&("Is valid".to_string(), "Yes".to_string())));
        assert!(rows.contains(&("Is unregistered".to_string(), "No".to_string())));
        assert!(rows.contains(&("Uninstaller type".to_string(), "Unknown".to_string())));
        assert!(!rows.iter().any(|(n, _)| n == "Product code"));
        assert!(!rows.iter().any(|(n, _)| n == "Comment"));
    }

    #[test]
    fn file_info_errors() {
        let e = ApplicationUninstallerEntry::default();
        assert_eq!(
            get_info(&e, InfoType::FileInfo),
            vec![("Error".to_string(), TABLE_ERROR_MISSING_UNINSTALLER.to_string())]
        );
        let mut msi = ApplicationUninstallerEntry::default();
        msi.uninstaller_kind = UninstallerType::Msiexec;
        // UninstallerFullFilename has no direct public setter; build via
        // UninstallString is not needed: emulate by checking the branch on a
        // missing path only when the field is set through set_uninstall_string.
        msi.set_uninstall_string(Some("MsiExec.exe /I{12345678-1234-1234-1234-123456789012}"));
        let rows = get_info(&msi, InfoType::FileInfo);
        assert_eq!(rows[0].0, "Error");
    }

    #[test]
    fn registry_requires_registered() {
        let e = ApplicationUninstallerEntry::default();
        assert_eq!(
            get_info(&e, InfoType::Registry),
            vec![("Error".to_string(), TABLE_ERROR_MISSING_REGISTRY.to_string())]
        );
    }

    #[test]
    fn certificate_missing() {
        let mut e = ApplicationUninstallerEntry::default();
        e.is_valid = false;
        assert_eq!(
            get_info(&e, InfoType::Certificate),
            vec![("Error".to_string(), TABLE_ERROR_NO_CERTIFICATE.to_string())]
        );
    }

    #[test]
    fn invalid_tab() {
        let e = ApplicationUninstallerEntry::default();
        assert_eq!(
            get_info(&e, InfoType::Invalid),
            vec![(
                "Error".to_string(),
                "Selected tab is invalid or not supported.".to_string()
            )]
        );
    }

    #[test]
    fn uninstaller_names() {
        assert_eq!(
            uninstaller_type_localised_name(UninstallerType::Msiexec),
            "Windows Installer"
        );
        assert_eq!(
            uninstaller_type_localised_name(UninstallerType::Nsis),
            "Nullsoft Scriptable Install System "
        );
    }
}
