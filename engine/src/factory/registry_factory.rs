//! Port of `UninstallTools/Factory/RegistryFactory.cs`.

use std::sync::Arc;

use app_model::config::UninstallToolsGlobalConfig;
use app_model::date_time::DateTimeValue;
use app_model::entry::ApplicationUninstallerEntry;
use app_model::localisation;
use app_model::progress::{ListGenerationCallback, ListGenerationProgress, ThreadedWorkSpreader};
use app_model::uninstaller_type::UninstallerType;
use kloc_tools::extensions::registry_key_ext::{get_key_name, get_string_safe_from_str};
use kloc_tools::extensions::string_ext;
use kloc_tools::io::file_size::FileSize;
use kloc_tools::tools::guid_tools::{self, GuidBytes};
use kloc_tools::tools::process_tools;
use kloc_tools::tools::registry_tools;
use kloc_tools::tools::machine_type::MachineType;
use winreg::RegKey;
use winreg::enums::*;

use super::application_entry_tools::cleanup_display_version;
use super::factory_threaded_helpers::MAX_THREADS_PER_DRIVE;
use super::i_uninstaller_factory::IUninstallerFactory;
use crate::infoadders::uninstaller_type_adder;

pub const REGISTRY_NAME_BUNDLE_PROVIDER_KEY: &str = "BundleProviderKey";
pub const REGISTRY_NAME_COMMENT: &str = "Comment";
pub const REGISTRY_NAME_DISPLAY_ICON: &str = "DisplayIcon";
pub const REGISTRY_NAME_DISPLAY_NAME: &str = "DisplayName";
pub const REGISTRY_NAME_DISPLAY_VERSION: &str = "DisplayVersion";
pub const REGISTRY_NAME_ESTIMATED_SIZE: &str = "EstimatedSize";
pub const REGISTRY_NAME_INSTALL_DATE: &str = "InstallDate";
pub const REGISTRY_NAME_INSTALL_LOCATION: &str = "InstallLocation";
pub const REGISTRY_NAME_INSTALL_SOURCE: &str = "InstallSource";
pub const REGISTRY_NAME_MODIFY_PATH: &str = "ModifyPath";
pub const REGISTRY_NAME_PARENT_KEY_NAME: &str = "ParentKeyName";
pub const REGISTRY_NAME_PUBLISHER: &str = "Publisher";
pub const REGISTRY_NAME_QUIET_UNINSTALL_STRING: &str = "QuietUninstallString";
pub const REGISTRY_NAMES_OF_URL_SOURCES: &[&str] = &["URLInfoAbout", "URLUpdateInfo", "HelpLink"];
pub const REGISTRY_NAME_SYSTEM_COMPONENT: &str = "SystemComponent";
pub const REGISTRY_NAME_UNINSTALL_STRING: &str = "UninstallString";
pub const REGISTRY_NAME_WINDOWS_INSTALLER: &str = "WindowsInstaller";

const REG_UNINSTALLERS_KEY_DIRECT: &str =
    "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall";
const REG_UNINSTALLERS_KEY_WOW: &str =
    "SOFTWARE\\Wow6432Node\\Microsoft\\Windows\\CurrentVersion\\Uninstall";
const HKLM_FULL: &str = "HKEY_LOCAL_MACHINE";
const HKCU_FULL: &str = "HKEY_CURRENT_USER";

/// Outcome of reading a registry value the way `RegistryKey.GetValue` returns
/// it in .NET, reduced to what the factory converts it into.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegValueData {
    String(String),
    Dword(u32),
    Qword(u64),
    /// Values whose `ToString()` in .NET is the type name (string[] / byte[]).
    Opaque(&'static str),
}

fn decode_reg_sz(bytes: &[u8]) -> String {
    let mut units: Vec<u16> = Vec::with_capacity(bytes.len() / 2);
    for chunk in bytes.chunks_exact(2) {
        units.push(u16::from_le_bytes([chunk[0], chunk[1]]));
    }
    // Trim at the first NUL terminator.
    let end = units.iter().position(|&c| c == 0).unwrap_or(units.len());
    String::from_utf16_lossy(&units[..end])
}

/// Read one registry value by name (`None` is the default value, which .NET
/// addresses with a null name; winreg uses the empty string).
/// `ExpandEnvironmentStringsW`: .NET expands `REG_EXPAND_SZ` values inside
/// `RegistryKey.GetValue`, while `get_raw_value` returns them verbatim.
fn expand_environment_string(input: &str) -> String {
    use windows::Win32::System::Environment::ExpandEnvironmentStringsW;
    let wide: Vec<u16> = input.encode_utf16().chain(std::iter::once(0)).collect();
    // First call with a known buffer; grow if the expansion needs more room.
    let mut out = vec![0u16; wide.len().max(32)];
    loop {
        // SAFETY: `wide` is NUL-terminated; `out` is a writable buffer whose
        // length is passed to the API. The windows crate wrapper derives the
        // buffer length from the slice.
        let needed = unsafe {
            ExpandEnvironmentStringsW(windows::core::PCWSTR(wide.as_ptr()), Some(&mut out))
        };
        if needed == 0 {
            return input.to_string();
        }
        if (needed as usize) <= out.len() {
            let len = out.iter().position(|&c| c == 0).unwrap_or(out.len());
            return String::from_utf16_lossy(&out[..len]);
        }
        out.resize(needed as usize, 0);
    }
}

fn read_reg_value(key: &RegKey, name: Option<&str>) -> Option<RegValueData> {
    let lookup = name.unwrap_or("");
    let raw = key.get_raw_value(lookup).ok()?;
    match raw.vtype {
        REG_SZ => Some(RegValueData::String(decode_reg_sz(&raw.bytes))),
        REG_EXPAND_SZ => Some(RegValueData::String(expand_environment_string(&decode_reg_sz(
            &raw.bytes,
        )))),
        REG_DWORD => {
            if raw.bytes.len() >= 4 {
                Some(RegValueData::Dword(u32::from_le_bytes([
                    raw.bytes[0],
                    raw.bytes[1],
                    raw.bytes[2],
                    raw.bytes[3],
                ])))
            } else {
                None
            }
        }
        REG_QWORD => {
            if raw.bytes.len() >= 8 {
                let mut b = [0u8; 8];
                b.copy_from_slice(&raw.bytes[..8]);
                Some(RegValueData::Qword(u64::from_le_bytes(b)))
            } else {
                None
            }
        }
        REG_MULTI_SZ => Some(RegValueData::Opaque("System.String[]")),
        REG_BINARY | REG_NONE => Some(RegValueData::Opaque("System.Byte[]")),
        _ => Some(RegValueData::Opaque("System.Byte[]")),
    }
}

/// `RegistryKeyExtensions.GetStringSafe`: `GetValue(name)?.ToString()` cut at
/// the first NUL and normalized.
fn get_string_safe(key: &RegKey, name: Option<&str>) -> Option<String> {
    let value = read_reg_value(key, name)?;
    let text = match value {
        RegValueData::String(s) => s,
        RegValueData::Dword(v) => v.to_string(),
        RegValueData::Qword(v) => v.to_string(),
        RegValueData::Opaque(t) => t.to_string(),
    };
    get_string_safe_from_str(Some(&text))
}

fn value_names(key: &RegKey) -> Vec<String> {
    key.enum_values()
        .filter_map(|r| r.ok())
        .map(|(name, _)| name)
        .collect()
}

/// `Convert.ToInt32(key.GetValue(name, 0))` with the conversions .NET allows.
fn get_value_as_i32(key: &RegKey, name: &str) -> Result<i32, ()> {
    match read_reg_value(key, Some(name)) {
        None => Ok(0),
        Some(RegValueData::Dword(v)) => Ok(v as i32),
        Some(RegValueData::Qword(v)) => i32::try_from(v).map_err(|_| ()),
        Some(RegValueData::String(s)) => s.trim().parse::<i32>().map_err(|_| ()),
        Some(RegValueData::Opaque(_)) => Err(()),
    }
}

/// `Convert.ToInt64(key.GetValue(name, 0))`.
fn get_value_as_i64(key: &RegKey, name: &str) -> Result<i64, ()> {
    match read_reg_value(key, Some(name)) {
        None => Ok(0),
        Some(RegValueData::Dword(v)) => Ok(v as i64),
        Some(RegValueData::Qword(v)) => i64::try_from(v).map_err(|_| ()),
        Some(RegValueData::String(s)) => s.trim().parse::<i64>().map_err(|_| ()),
        Some(RegValueData::Opaque(_)) => Err(()),
    }
}

/// `RegistryFactory.GetInstallDate` helper: `YYYYMMDD`, falling back to
/// `YYYYDDMM` on out-of-range values. Returns `DateTimeValue::MIN_VALUE` when
/// the string is absent or unparsable.
pub fn get_install_date_from_string(date_string: Option<&str>) -> DateTimeValue {
    let Some(date_string) = date_string else {
        return DateTimeValue::MIN_VALUE;
    };
    if date_string.chars().count() != 8 {
        return DateTimeValue::MIN_VALUE;
    }
    let bytes = date_string.as_bytes();
    if !bytes.is_ascii() {
        return DateTimeValue::MIN_VALUE;
    }
    let part = |a: usize, b: usize| -> Option<i32> { date_string[a..b].parse::<i32>().ok() };
    let Some(y) = part(0, 4) else {
        return DateTimeValue::MIN_VALUE;
    };
    let Some(m) = part(4, 6) else {
        return DateTimeValue::MIN_VALUE;
    };
    let Some(d) = part(6, 8) else {
        return DateTimeValue::MIN_VALUE;
    };
    match valid_date(y, m, d) {
        Some(date) => date,
        None => match (part(0, 4), part(6, 8), part(4, 6)) {
            (Some(y), Some(m), Some(d)) => valid_date(y, m, d).unwrap_or(DateTimeValue::MIN_VALUE),
            _ => DateTimeValue::MIN_VALUE,
        },
    }
}

fn valid_date(y: i32, m: i32, d: i32) -> Option<DateTimeValue> {
    if !(1..=9999).contains(&y) || !(1..=12).contains(&m) {
        return None;
    }
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let days = match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return None,
    };
    if d < 1 || d > days {
        return None;
    }
    Some(DateTimeValue::new(y, m as u32, d as u32, 0, 0, 0))
}

/// `RegistryFactory.GetIsUpdate` pure part.
pub fn get_is_update_from_values(
    parent_key_name: Option<&str>,
    release_type: Option<&str>,
    default_value: Option<&str>,
) -> bool {
    if let Some(p) = parent_key_name {
        if !p.is_empty() {
            return true;
        }
    }
    if let Some(rt) = release_type {
        if !rt.is_empty() && string_ext::contains_any(rt, &["Update", "Hotfix"], string_ext::Comparison::OrdinalIgnoreCase) {
            return true;
        }
    }
    let Some(default_value) = default_value else {
        return false;
    };
    if default_value.is_empty() {
        return false;
    }
    let chars: Vec<char> = default_value.chars().collect();
    chars.len() > 6
        && chars[0] == 'K'
        && chars[1] == 'B'
        && chars[2].is_numeric()
        && chars[chars.len() - 1].is_numeric()
}

/// `RegistryFactory.GetUninstallerType` pure part.
pub fn get_uninstaller_type_from_values(
    windows_installer: i32,
    value_names: &[String],
    key_name: &str,
    uninstall_string: Option<&str>,
) -> UninstallerType {
    if windows_installer != 0 {
        return UninstallerType::Msiexec;
    }
    if value_names.iter().any(|x| x.contains("Inno Setup:")) {
        return UninstallerType::InnoSetup;
    }
    if key_name.starts_with("Steam App ") {
        return UninstallerType::Steam;
    }
    match uninstall_string {
        Some(s) if !s.is_empty() => uninstaller_type_adder::get_uninstaller_type(s),
        _ => UninstallerType::Unknown,
    }
}

/// One registry key tracked as full path + whether it lives in the 64-bit
/// view. Reopening by path keeps the work data `Send + Sync`; the handle is
/// closed (dropped) at the end of each work item, matching the C# `finally`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegistryKeyRef {
    pub full_path: String,
    pub is_64_bit: bool,
}

impl RegistryKeyRef {
    fn key_name(&self) -> String {
        get_key_name(&self.full_path)
    }
}

pub struct RegistryFactory {
    windows_installer_valid_guids: Vec<GuidBytes>,
}

impl RegistryFactory {
    pub fn new(windows_installer_valid_guids: Vec<GuidBytes>) -> Self {
        Self {
            windows_installer_valid_guids,
        }
    }

    fn parent_registry_keys() -> Vec<RegistryKeyRef> {
        let mut keys = Vec::new();
        let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let mut push = |hive: &RegKey, hive_name: &str, sub: &str, is64: bool| {
            if let Ok(_key) = hive.open_subkey_with_flags(sub, KEY_READ) {
                keys.push(RegistryKeyRef {
                    full_path: format!("{hive_name}\\{sub}"),
                    is_64_bit: is64,
                });
            }
        };
        if process_tools::is_64_bit_process() {
            push(&hklm, HKLM_FULL, REG_UNINSTALLERS_KEY_DIRECT, true);
            push(&hkcu, HKCU_FULL, REG_UNINSTALLERS_KEY_DIRECT, true);
            push(&hklm, HKLM_FULL, REG_UNINSTALLERS_KEY_WOW, false);
            push(&hkcu, HKCU_FULL, REG_UNINSTALLERS_KEY_WOW, false);
        } else {
            push(&hklm, HKLM_FULL, REG_UNINSTALLERS_KEY_DIRECT, false);
            push(&hkcu, HKCU_FULL, REG_UNINSTALLERS_KEY_DIRECT, false);
        }
        keys
    }

    fn get_about_url(key: &RegKey) -> Option<String> {
        for source in REGISTRY_NAMES_OF_URL_SOURCES {
            if let Some(v) = get_string_safe(key, Some(source)) {
                if !v.is_empty() && v.contains('.') {
                    return Some(v);
                }
            }
        }
        None
    }

    fn get_estimated_size(key: &RegKey) -> FileSize {
        match get_value_as_i64(key, REGISTRY_NAME_ESTIMATED_SIZE) {
            Ok(v) => FileSize::from_kilobytes(v),
            Err(()) => FileSize::EMPTY,
        }
    }

    fn get_key_fuzzy(key: &RegKey, key_name: &str) -> Option<String> {
        let uninstall_string = get_string_safe(key, Some(key_name));
        match uninstall_string {
            None => {
                let names = value_names(key);
                let mut found = None;
                for name in names {
                    if name.to_lowercase().starts_with(&key_name.to_lowercase()) {
                        if let Some(v) = get_string_safe(key, Some(&name)) {
                            if !v.is_empty() {
                                found = Some(v);
                                break;
                            }
                        }
                    }
                }
                found
            }
            Some(v) => Some(v),
        }
    }

    fn get_uninstall_string(key: &RegKey) -> Option<String> {
        Self::get_key_fuzzy(key, REGISTRY_NAME_UNINSTALL_STRING)
            .or_else(|| Self::get_quiet_uninstall_string(key))
    }

    fn get_quiet_uninstall_string(key: &RegKey) -> Option<String> {
        Self::get_key_fuzzy(key, REGISTRY_NAME_QUIET_UNINSTALL_STRING)
    }

    fn get_guid(key: &RegKey, key_name: &str) -> GuidBytes {
        if let Some(temp_guid_string) = get_string_safe(key, Some(REGISTRY_NAME_BUNDLE_PROVIDER_KEY)) {
            if let Some(g) = guid_tools::guid_try_parse(&temp_guid_string) {
                return g;
            }
        }
        if let Some(g) = guid_tools::try_extract_guid(key_name) {
            return g;
        }
        let uninstall_string = Self::get_uninstall_string(key).unwrap_or_default();
        guid_tools::try_extract_guid(&uninstall_string).unwrap_or(guid_tools::EMPTY)
    }

    fn get_basic_information(key: &RegKey, full_path: &str) -> ApplicationUninstallerEntry {
        let mut entry = ApplicationUninstallerEntry::new();
        entry.registry_path = Some(full_path.to_string());
        entry.registry_key_name = Some(get_key_name(full_path));
        entry.comment = get_string_safe(key, Some(REGISTRY_NAME_COMMENT));
        if let Some(raw) = get_string_safe(key, Some(REGISTRY_NAME_DISPLAY_NAME)) {
            entry.set_raw_display_name(Some(&raw));
        }
        entry.display_version = cleanup_display_version(
            get_string_safe(key, Some(REGISTRY_NAME_DISPLAY_VERSION)).as_deref(),
        );
        entry.parent_key_name = get_string_safe(key, Some(REGISTRY_NAME_PARENT_KEY_NAME));
        entry.publisher = get_string_safe(key, Some(REGISTRY_NAME_PUBLISHER));
        let uninstall = Self::get_uninstall_string(key);
        entry.set_uninstall_string(uninstall.as_deref());
        entry.quiet_uninstall_string = Self::get_quiet_uninstall_string(key);
        if let Some(v) = get_string_safe(key, Some(REGISTRY_NAME_MODIFY_PATH)) {
            entry.set_modify_path(Some(&v));
        }
        if let Some(v) = get_string_safe(key, Some(REGISTRY_NAME_INSTALL_LOCATION)) {
            entry.set_install_location(Some(&v));
        }
        if let Some(v) = get_string_safe(key, Some(REGISTRY_NAME_INSTALL_SOURCE)) {
            entry.set_install_source(Some(&v));
        }
        entry.system_component = get_value_as_i32(key, REGISTRY_NAME_SYSTEM_COMPONENT)
            .map(|v| v != 0)
            .unwrap_or(false);
        if let Some(v) = get_string_safe(key, Some(REGISTRY_NAME_DISPLAY_ICON)) {
            entry.set_display_icon(Some(&v));
        }
        entry
    }

    fn get_install_date(key: &RegKey) -> DateTimeValue {
        let date_string = get_string_safe(key, Some(REGISTRY_NAME_INSTALL_DATE));
        get_install_date_from_string(date_string.as_deref())
    }

    fn get_is_update(key: &RegKey) -> bool {
        let parent_key_name = get_string_safe(key, Some(REGISTRY_NAME_PARENT_KEY_NAME));
        let release_type = get_string_safe(key, Some("ReleaseType"));
        let default_value = get_string_safe(key, None);
        get_is_update_from_values(
            parent_key_name.as_deref(),
            release_type.as_deref(),
            default_value.as_deref(),
        )
    }

    fn get_protected_flag(key: &RegKey) -> bool {
        get_value_as_i32(key, "NoRemove")
            .map(|v| v != 0)
            .unwrap_or(false)
    }

    fn get_uninstaller_type(key: &RegKey, key_name: &str) -> UninstallerType {
        let windows_installer = get_value_as_i32(key, REGISTRY_NAME_WINDOWS_INSTALLER).unwrap_or(0);
        let names = value_names(key);
        let uninstall_string = Self::get_uninstall_string(key);
        get_uninstaller_type_from_values(
            windows_installer,
            &names,
            key_name,
            uninstall_string.as_deref(),
        )
    }

    fn try_create_from_registry(
        key: &RegKey,
        full_path: &str,
        is64_bit: bool,
        valid_guids: &[GuidBytes],
    ) -> Option<ApplicationUninstallerEntry> {
        let key_name = get_key_name(full_path);
        let mut entry = Self::get_basic_information(key, full_path);
        entry.is_registered = true;

        if entry.raw_display_name().is_none() {
            if entry.publisher.is_none()
                && !entry.uninstall_possible()
                && !entry.quiet_uninstall_possible()
            {
                return None;
            }
            entry.set_raw_display_name(Some(""));
        }

        entry.is_protected = Self::get_protected_flag(key);
        entry.install_date = Self::get_install_date(key);
        entry.estimated_size = Self::get_estimated_size(key);
        entry.about_url = Self::get_about_url(key);
        entry.is64_bit = if is64_bit {
            MachineType::X64
        } else {
            MachineType::X86
        };
        entry.is_update = Self::get_is_update(key);
        entry.bundle_provider_key = Self::get_guid(key, &key_name);
        entry.uninstaller_kind = Self::get_uninstaller_type(key, &key_name);

        if entry.uninstaller_kind != UninstallerType::Msiexec
            && entry.bundle_provider_key != guid_tools::EMPTY
            && !entry.uninstall_possible()
            && !entry.quiet_uninstall_possible()
            && valid_guids.contains(&entry.bundle_provider_key)
        {
            entry.uninstaller_kind = UninstallerType::Msiexec;
        }

        Some(entry)
    }
}

impl IUninstallerFactory for RegistryFactory {
    fn get_uninstaller_entries(
        &self,
        progress_callback: Option<&ListGenerationCallback>,
    ) -> Vec<ApplicationUninstallerEntry> {
        let callback: ListGenerationCallback = match progress_callback {
            Some(cb) => cb.clone(),
            None => Arc::new(|_| Ok(())),
        };

        let _ = callback(&ListGenerationProgress::new(
            0,
            -1,
            localisation::PROGRESS_REGISTRY_GATHERING,
        ));

        let mut uninstaller_registry_keys: Vec<RegistryKeyRef> = Vec::new();
        for parent in Self::parent_registry_keys() {
            let Ok(parent_key) = registry_tools::open_registry_key_read(&parent.full_path) else {
                continue;
            };
            let subkey_names = match parent_key.enum_keys().collect::<Result<Vec<String>, _>>() {
                Ok(names) => names,
                Err(e) => {
                    eprintln!(
                        "Failed to enumerate registry key {} - {e}",
                        parent.full_path
                    );
                    continue;
                }
            };
            for subkey_name in subkey_names {
                let child_path = format!("{}\\{subkey_name}", parent.full_path);
                if let Ok(child) = parent_key.open_subkey_with_flags(&subkey_name, KEY_READ) {
                    drop(child);
                    uninstaller_registry_keys.push(RegistryKeyRef {
                        full_path: child_path,
                        is_64_bit: parent.is_64_bit,
                    });
                }
            }
        }

        let valid_guids = Arc::new(self.windows_installer_valid_guids.clone());
        let work_logic = Arc::new(
            move |data: &RegistryKeyRef, state: &mut Vec<ApplicationUninstallerEntry>| {
                match registry_tools::open_registry_key_read(&data.full_path) {
                    Ok(key) => {
                        if let Some(entry) = RegistryFactory::try_create_from_registry(
                            &key,
                            &data.full_path,
                            data.is_64_bit,
                            &valid_guids,
                        ) {
                            state.push(entry);
                        }
                    }
                    Err(e) => {
                        eprintln!("Failed to extract reg entry {} - {e}", data.full_path);
                    }
                }
            },
        );
        let state_generator = Arc::new(|list: &[RegistryKeyRef]| Vec::with_capacity(list.len()));
        let name_getter = Arc::new(|pair: &RegistryKeyRef| {
            let key_name = pair.key_name();
            let file_name = std::path::Path::new(&key_name)
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            Some(localisation::PROGRESS_REGISTRY_PROCESSING.replace("{0}", &file_name))
        });

        let mut work_spreader: ThreadedWorkSpreader<RegistryKeyRef, Vec<ApplicationUninstallerEntry>> =
            ThreadedWorkSpreader::new(MAX_THREADS_PER_DRIVE, work_logic, state_generator, name_getter)
                .expect("MaxThreadsPerDrive is 2");

        let data_buckets = vec![uninstaller_registry_keys];
        work_spreader.start(&data_buckets, callback);

        let _ = (UninstallToolsGlobalConfig::scan_registry, string_ext::Comparison::Ordinal);
        work_spreader.join().into_iter().flatten().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn install_date_parses_yyyymmdd_and_fallback() {
        let d = get_install_date_from_string(Some("20240131"));
        assert_eq!(d, DateTimeValue::new(2024, 1, 31, 0, 0, 0));
        // 20243101 is invalid as YYYYMMDD (month 31) so YYYYDDMM applies.
        let fallback = get_install_date_from_string(Some("20243101"));
        assert_eq!(fallback, DateTimeValue::new(2024, 1, 31, 0, 0, 0));
        // 20241301 fails YYYYMMDD (month 13) and succeeds as YYYYDDMM (2024-01-13).
        assert_eq!(
            get_install_date_from_string(Some("20241301")),
            DateTimeValue::new(2024, 1, 13, 0, 0, 0)
        );
        assert_eq!(get_install_date_from_string(Some("20241332")), DateTimeValue::MIN_VALUE);
        assert_eq!(get_install_date_from_string(Some("2024")), DateTimeValue::MIN_VALUE);
        assert_eq!(get_install_date_from_string(Some("xxxxxxxx")), DateTimeValue::MIN_VALUE);
        assert_eq!(get_install_date_from_string(None), DateTimeValue::MIN_VALUE);
    }

    #[test]
    fn is_update_rules() {
        assert!(get_is_update_from_values(Some("Parent"), None, None));
        assert!(get_is_update_from_values(None, Some("Security Update"), None));
        assert!(get_is_update_from_values(None, Some("Hotfix"), None));
        assert!(get_is_update_from_values(None, None, Some("KB1234567")));
        assert!(get_is_update_from_values(None, None, Some("KB12345")));
        assert!(!get_is_update_from_values(None, None, Some("KB1234")));
        assert!(!get_is_update_from_values(None, None, Some("KBabcde")));
        assert!(!get_is_update_from_values(None, None, Some("")));
        assert!(!get_is_update_from_values(None, None, None));
    }

    #[test]
    fn uninstaller_type_rules() {
        let names = vec!["Inno Setup: App Path".to_string()];
        assert_eq!(
            get_uninstaller_type_from_values(1, &[], "App", Some("x.exe")),
            UninstallerType::Msiexec
        );
        assert_eq!(
            get_uninstaller_type_from_values(0, &names, "App", Some("x.exe")),
            UninstallerType::InnoSetup
        );
        assert_eq!(
            get_uninstaller_type_from_values(0, &[], "Steam App 10", None),
            UninstallerType::Steam
        );
        assert_eq!(
            get_uninstaller_type_from_values(0, &[], "App", None),
            UninstallerType::Unknown
        );
    }
}
