//! Port of `UninstallTools/Startup/Normal/*` (`StartupPointData`,
//! `StartupEntryFactory`, `StartupEntry`, `NewStartupDisable`,
//! `OldStartupDisable`, `StartupEntryManager`).

use std::path::Path;

use app_model::startup::{StartupEntryBase, StartupKind};
use kloc_tools::extensions::registry_key_ext::get_string_safe_from_str;
use kloc_tools::native::csidl::Csidl;
use kloc_tools::string_tools::strip_string_from_version_number;
use kloc_tools::tools::{path_tools, registry_tools, windows_tools};
use winreg::enums::*;
use winreg::RegKey;

use crate::startup::{file_name_without_extension, fill_information_from_file, unknown_name};

#[derive(Debug, Clone)]
pub struct StartupPointData {
    pub all_users: bool,
    pub is_reg_key: bool,
    pub is_run_once: bool,
    pub is_wow: bool,
    pub name: String,
    pub path: String,
}

impl StartupPointData {
    fn new(
        all_users: bool,
        is_reg_key: bool,
        is_run_once: bool,
        is_wow: bool,
        name: &str,
        path: String,
    ) -> Self {
        Self {
            all_users,
            is_reg_key,
            is_run_once,
            is_wow,
            name: name.to_string(),
            path,
        }
    }
}

/// `StartupEntryFactory.RunLocations` in declaration order, including the
/// `HKLM\RunOnce)`/`HKCU\RunOnce)` typo names.
pub fn run_locations() -> Vec<StartupPointData> {
    vec![
        StartupPointData::new(
            true,
            true,
            false,
            true,
            r"HKLM\Wow\Run",
            r"HKEY_LOCAL_MACHINE\Software\Wow6432Node\Microsoft\Windows\CurrentVersion\Run"
                .to_string(),
        ),
        StartupPointData::new(
            true,
            true,
            true,
            true,
            r"HKLM\Wow\RunOnce",
            r"HKEY_LOCAL_MACHINE\Software\Wow6432Node\Microsoft\Windows\CurrentVersion\RunOnce"
                .to_string(),
        ),
        StartupPointData::new(
            true,
            true,
            false,
            false,
            r"HKLM\Run",
            r"HKEY_LOCAL_MACHINE\Software\Microsoft\Windows\CurrentVersion\Run".to_string(),
        ),
        StartupPointData::new(
            false,
            true,
            false,
            false,
            r"HKCU\Run",
            r"HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Run".to_string(),
        ),
        StartupPointData::new(
            true,
            true,
            true,
            false,
            r"HKLM\RunOnce)",
            r"HKEY_LOCAL_MACHINE\Software\Microsoft\Windows\CurrentVersion\RunOnce".to_string(),
        ),
        StartupPointData::new(
            false,
            true,
            true,
            false,
            r"HKCU\RunOnce)",
            r"HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\RunOnce".to_string(),
        ),
        StartupPointData::new(
            false,
            false,
            false,
            false,
            r"User\Startup",
            windows_tools::get_environment_path(Csidl::Startup),
        ),
        StartupPointData::new(
            true,
            false,
            false,
            false,
            r"Common\Startup",
            windows_tools::get_environment_path(Csidl::CommonStartup),
        ),
    ]
}

/// `new StartupEntry(dataPoint, fileName, targetString)`.
pub fn new_startup_entry(
    data_point: &StartupPointData,
    file_name: &str,
    target_string: Option<&str>,
) -> StartupEntryBase {
    let mut entry = StartupEntryBase::default();
    entry.all_users = data_point.all_users;
    entry.is_reg_key = data_point.is_reg_key;
    entry.is_run_once = data_point.is_run_once;
    entry.entry_long_name = Some(file_name.to_string());
    entry.parent_short_name = Some(data_point.name.clone());
    entry.parent_long_name = Some(data_point.path.trim_end_matches('\\').to_string());
    entry.command = Some(target_string.unwrap_or("").to_string());
    entry.kind = StartupKind::Normal;

    if !file_name.is_empty() {
        entry.program_name = Some(if data_point.is_reg_key {
            file_name.to_string()
        } else {
            file_name_without_extension(file_name)
        });
    }

    if let Some(target) = target_string {
        if !target.is_empty() {
            entry.command = Some(target.to_string());
            entry.command_file_path = StartupEntryBase::process_command_string(Some(target));
            if let Some(cmd_path) = entry.command_file_path.clone() {
                fill_information_from_file(&mut entry, &cmd_path);
            }
            if entry.program_name.as_deref().unwrap_or("").is_empty() {
                entry.program_name = entry.program_name_trimmed.clone();
            }
        }
    }

    if entry.program_name.as_deref().unwrap_or("").is_empty() {
        entry.program_name = Some(
            target_string
                .map(str::to_string)
                .or_else(|| Some(data_point.name.clone()))
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| unknown_name().to_string()),
        );
    }
    if entry.program_name_trimmed.as_deref().unwrap_or("").is_empty() {
        entry.program_name_trimmed = entry
            .program_name
            .as_deref()
            .map(strip_string_from_version_number);
    }
    entry
}

/// `StartupEntryFactory.GetStartupItems`.
pub fn get_startup_items() -> Vec<StartupEntryBase> {
    let mut results = Vec::new();
    for point in run_locations() {
        if point.is_reg_key {
            results.extend(get_reg_startup_items(&point));
        } else {
            results.extend(get_drive_startup_items(&point));
        }
    }
    add_disable_info(results)
}

fn get_drive_startup_items(point: &StartupPointData) -> Vec<StartupEntryBase> {
    let mut out = Vec::new();
    let dir = Path::new(&point.path);
    if !dir.exists() {
        return out;
    }
    let Ok(iter) = std::fs::read_dir(dir) else {
        return out;
    };
    for item in iter.flatten() {
        let name = item.file_name().to_string_lossy().to_string();
        let ext = Path::new(&name)
            .extension()
            .map(|e| e.to_string_lossy().to_string())
            .unwrap_or_default();
        if !ext.eq_ignore_ascii_case("lnk") {
            continue;
        }
        let full = item.path().to_string_lossy().to_string();
        let Ok(target) = windows_tools::resolve_shortcut(&full) else {
            continue;
        };
        let target_opt = if target.is_empty() { None } else { Some(target.as_str()) };
        out.push(new_startup_entry(point, &name, target_opt));
    }
    out
}

fn get_reg_startup_items(point: &StartupPointData) -> Vec<StartupEntryBase> {
    let mut results = Vec::new();
    match registry_tools::open_registry_key_read(&point.path) {
        Ok(key) => {
            for name in key.enum_values().flatten().map(|(n, _)| n) {
                let Some(result) = reg_get_string_safe(&key, Some(&name)) else {
                    continue;
                };
                if result.is_empty() {
                    continue;
                }
                results.push(new_startup_entry(point, &name, Some(&result)));
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            // Key doesn't exist, create it
            let _ = registry_tools::create_sub_key_recursively(&point.path);
        }
        Err(_) => {
            // SecurityException path: trace and return what we have.
        }
    }
    results
}

/// `RegistryKey.GetStringSafe(name)` reader.
pub(crate) fn reg_get_string_safe(key: &RegKey, name: Option<&str>) -> Option<String> {
    let raw = key.get_raw_value(name.unwrap_or("")).ok()?;
    let s = match raw.vtype {
        REG_SZ | REG_EXPAND_SZ => {
            let units: Vec<u16> = raw
                .bytes
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect();
            let end = units.iter().position(|&u| u == 0).unwrap_or(units.len());
            String::from_utf16_lossy(&units[..end])
        }
        _ => return None,
    };
    get_string_safe_from_str(Some(&s))
}

// ---------------------------------------------------------------------------
// Disable schemes
// ---------------------------------------------------------------------------

const DISABLED_BYTES: [u8; 12] = [0x03, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
const ENABLED_BYTES: [u8; 12] = [0x02, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];

const BACKUP_EXTENSION: &str = ".Startup";

const DRIVE_DISABLED_KEY_PATH: &str = r"HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Shared Tools\MSConfig\startupfolder";
const REGISTRY_DISABLED_KEY_PATH: &str = r"HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Shared Tools\MSConfig\startupreg";

const STARTUP_APPROVED_ROOT: &str =
    r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved";

fn is_windows_8_or_newer() -> bool {
    // C# `Environment.OSVersion.Version < WindowsTools.Windows8`.
    let Ok(key) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(
        r"SOFTWARE\Microsoft\Windows NT\CurrentVersion",
    ) else {
        return true;
    };
    let major: u32 = key.get_value("CurrentMajorVersionNumber").unwrap_or(6);
    let minor: u32 = key.get_value("CurrentMinorVersionNumber").unwrap_or(2);
    (major, minor) >= (6, 2)
}

fn drive_disable_backup_path() -> String {
    Path::new(&windows_tools::get_environment_path(Csidl::Windows))
        .join("pss")
        .to_string_lossy()
        .to_string()
}

fn get_startup_approved_key(entry: &StartupEntryBase) -> String {
    if !entry.is_reg_key {
        return if entry.all_users {
            format!(r"HKEY_LOCAL_MACHINE\{STARTUP_APPROVED_ROOT}\StartupFolder")
        } else {
            format!(r"HKEY_CURRENT_USER\{STARTUP_APPROVED_ROOT}\StartupFolder")
        };
    }

    if entry.is_run_once {
        if entry.all_users {
            let is_wow = entry
                .parent_long_name
                .as_deref()
                .map(|p| p.contains("Wow6432Node"))
                .unwrap_or(false);
            return if is_wow {
                format!(r"HKEY_LOCAL_MACHINE\{STARTUP_APPROVED_ROOT}\RunOnce32")
            } else {
                format!(r"HKEY_LOCAL_MACHINE\{STARTUP_APPROVED_ROOT}\RunOnce")
            };
        }
        return format!(r"HKEY_CURRENT_USER\{STARTUP_APPROVED_ROOT}\RunOnce");
    }

    if entry.all_users {
        let is_wow = entry
            .parent_long_name
            .as_deref()
            .map(|p| p.contains("Wow6432Node"))
            .unwrap_or(false);
        return if is_wow {
            format!(r"HKEY_LOCAL_MACHINE\{STARTUP_APPROVED_ROOT}\Run32")
        } else {
            format!(r"HKEY_LOCAL_MACHINE\{STARTUP_APPROVED_ROOT}\Run")
        };
    }
    format!(r"HKEY_CURRENT_USER\{STARTUP_APPROVED_ROOT}\Run")
}

fn new_get_disabled(entry: &StartupEntryBase) -> bool {
    let path = get_startup_approved_key(entry);
    let Ok(key) = registry_tools::create_sub_key_recursively(&path) else {
        return false;
    };
    let name = entry.entry_long_name.as_deref().unwrap_or("");
    match key.get_raw_value(name) {
        Ok(raw) if raw.vtype == REG_BINARY && !raw.bytes.is_empty() => raw.bytes[0] != 0x02,
        _ => false,
    }
}

fn new_set_disabled(entry: &StartupEntryBase, disabled: bool) {
    let path = get_startup_approved_key(entry);
    if let Ok(key) = registry_tools::create_sub_key_recursively(&path) {
        let bytes = if disabled { DISABLED_BYTES } else { ENABLED_BYTES };
        let value = winreg::RegValue {
            bytes: bytes.to_vec().into(),
            vtype: REG_BINARY,
        };
        let _ = key.set_raw_value(entry.entry_long_name.as_deref().unwrap_or(""), &value);
    }
}

fn new_still_exists(entry: &StartupEntryBase) -> bool {
    if entry.is_reg_key {
        if let Some(parent) = &entry.parent_long_name {
            if let Ok(key) = registry_tools::open_registry_key_read(parent) {
                return reg_get_string_safe(&key, entry.entry_long_name.as_deref())
                    .map(|s| !s.is_empty())
                    .unwrap_or(false);
            }
        }
        return false;
    }
    entry
        .full_long_name()
        .map(|p| Path::new(&p).exists())
        .unwrap_or(false)
}

pub fn add_disable_info(existing_entries: Vec<StartupEntryBase>) -> Vec<StartupEntryBase> {
    if is_windows_8_or_newer() {
        let mut out = existing_entries;
        for entry in out.iter_mut() {
            if new_get_disabled(entry) {
                entry.disabled = true;
            }
        }
        out
    } else {
        old_add_disable_info(existing_entries)
    }
}

// Old (pre-Windows 8) disable scheme -----------------------------------------

fn old_disable_path(entry: &StartupEntryBase) -> String {
    match &entry.backup_path {
        Some(p) if !p.is_empty() => p.clone(),
        _ => Path::new(&drive_disable_backup_path())
            .join(format!(
                "{}{}",
                entry.entry_long_name.as_deref().unwrap_or(""),
                BACKUP_EXTENSION
            ))
            .to_string_lossy()
            .to_string(),
    }
}

fn old_disabled_subkey_name(entry: &StartupEntryBase) -> String {
    if entry.is_reg_key {
        entry.entry_long_name.clone().unwrap_or_default()
    } else {
        entry
            .full_long_name()
            .unwrap_or_default()
            .replace('\\', "^")
    }
}

fn old_add_disable_info(existing_entries: Vec<StartupEntryBase>) -> Vec<StartupEntryBase> {
    let mut out = existing_entries;

    // Disabled registry values
    if let Ok(reg_dis_key) = registry_tools::create_sub_key_recursively(REGISTRY_DISABLED_KEY_PATH) {
        let subkeys: Vec<String> = reg_dis_key.enum_keys().flatten().collect();
        for subkey_name in subkeys {
            let Ok(sub) = reg_dis_key.open_subkey(&subkey_name) else {
                continue;
            };
            let key = reg_get_string_safe(&sub, Some("key")).unwrap_or_default();
            let hkey = reg_get_string_safe(&sub, Some("hkey")).unwrap_or_default();
            let item = reg_get_string_safe(&sub, Some("item")).unwrap_or_default();
            let command = reg_get_string_safe(&sub, Some("command")).unwrap_or_default();
            if key.is_empty() || hkey.is_empty() || item.is_empty() || command.is_empty() {
                continue;
            }
            let Ok(root) = registry_tools::get_key_root(Some(&hkey), false) else {
                continue;
            };
            let location = format!(r"{}\{}", root, key);
            if location.trim().is_empty() {
                continue;
            }
            let run_location = run_locations()
                .into_iter()
                .find(|x| path_tools::paths_equal(&location, &x.path));
            if let Some(run_loc) = run_location {
                let mut entry = new_startup_entry(&run_loc, &item, Some(&command));
                entry.disabled = true;
                out.push(entry);
            }
        }
    }

    // Disabled startup folder shortcuts
    if let Ok(hdd_dis_key) = registry_tools::create_sub_key_recursively(DRIVE_DISABLED_KEY_PATH) {
        let subkeys: Vec<String> = hdd_dis_key.enum_keys().flatten().collect();
        for subkey_name in subkeys {
            let Ok(sub) = hdd_dis_key.open_subkey(&subkey_name) else {
                continue;
            };
            let path = reg_get_string_safe(&sub, Some("path"));
            let location = reg_get_string_safe(&sub, Some("location"));
            let backup = reg_get_string_safe(&sub, Some("backup"));
            let command = reg_get_string_safe(&sub, Some("command"));
            let (Some(path), Some(location), Some(backup), Some(command)) =
                (path, location, backup, command)
            else {
                continue;
            };
            let run_location = run_locations()
                .into_iter()
                .find(|x| path_tools::paths_equal(&x.path, &location));
            let Some(run_loc) = run_location else {
                continue;
            };
            let file_name = path_tools::get_name(&path);
            let mut entry = new_startup_entry(&run_loc, &file_name, Some(&command));
            entry.backup_path = Some(backup);
            entry.disabled = true;
            out.push(entry);
        }
    }

    out
}

fn old_delete_record(entry: &StartupEntryBase) {
    let store_path = if entry.is_reg_key {
        REGISTRY_DISABLED_KEY_PATH
    } else {
        DRIVE_DISABLED_KEY_PATH
    };
    if let Ok(store) = registry_tools::open_registry_key(store_path, true) {
        let wanted = old_disabled_subkey_name(entry).to_lowercase();
        let existing: Option<String> = store
            .enum_keys()
            .flatten()
            .find(|x| x.to_lowercase() == wanted);
        if let Some(sub) = existing {
            let _ = store.delete_subkey(sub);
        }
    }
}

fn old_create_disabled_entry(entry: &StartupEntryBase, new_entry_path: &str) {
    let store_path = if entry.is_reg_key {
        REGISTRY_DISABLED_KEY_PATH
    } else {
        DRIVE_DISABLED_KEY_PATH
    };
    let Ok(store) = registry_tools::create_sub_key_recursively(store_path) else {
        return;
    };
    let subkey_name = old_disabled_subkey_name(entry);
    let wanted = subkey_name.to_lowercase();
    if let Some(old) = store
        .enum_keys()
        .flatten()
        .find(|x| x.to_lowercase() == wanted)
    {
        let _ = store.delete_subkey(old);
    }
    let Ok((sub, _)) = store.create_subkey(&subkey_name) else {
        return;
    };
    let set_sz = |name: &str, value: &str| {
        let _ = sub.set_value(name, &value.to_string());
    };
    if entry.is_reg_key {
        let parent = entry.parent_long_name.clone().unwrap_or_default();
        set_sz(
            "key",
            &registry_tools::strip_key_root(Some(&parent)).unwrap_or_default(),
        );
        set_sz("item", entry.entry_long_name.as_deref().unwrap_or(""));
        set_sz(
            "hkey",
            &registry_tools::get_key_root(Some(&parent), true).unwrap_or_default(),
        );
        set_sz("inimapping", "0");
    } else {
        let name = file_name_without_extension(entry.entry_long_name.as_deref().unwrap_or(""));
        set_sz("item", &name);
        set_sz("path", &entry.full_long_name().unwrap_or_default());
        set_sz("location", entry.parent_long_name.as_deref().unwrap_or(""));
        set_sz("backup", new_entry_path);
        set_sz("backupExtension", BACKUP_EXTENSION);
    }
    set_sz("command", entry.command.as_deref().unwrap_or(""));

    let now = local_now();
    let _ = sub.set_value("YEAR", &(now.0 as u32));
    let _ = sub.set_value("MONTH", &(now.1 as u32));
    let _ = sub.set_value("DAY", &(now.2 as u32));
    let _ = sub.set_value("HOUR", &(now.3 as u32));
    let _ = sub.set_value("MINUTE", &(now.4 as u32));
    let _ = sub.set_value("SECOND", &(now.5 as u32));
}

fn old_set_disabled(entry: &mut StartupEntryBase, disabled: bool) {
    if entry.disabled == disabled {
        return;
    }

    if disabled {
        let new_path = old_disable_path(entry);
        if entry.is_reg_key {
            let _ = remove_registry_value_raw(entry);
        } else {
            let full = entry.full_long_name().unwrap_or_default();
            if Path::new(&full).exists() {
                let _ = std::fs::remove_file(&new_path);
                let _ = std::fs::create_dir_all(drive_disable_backup_path());
                if std::fs::rename(&full, &new_path).is_ok() {
                    entry.backup_path = Some(new_path.clone());
                }
            } else {
                return;
            }
        }
        old_create_disabled_entry(entry, &new_path);
        entry.disabled = true;
    } else {
        if !entry.is_reg_key {
            let old_path = old_disable_path(entry);
            let full = entry.full_long_name().unwrap_or_default();
            if Path::new(&old_path).exists() {
                let _ = std::fs::remove_file(&full);
                let _ = std::fs::rename(&old_path, &full);
            } else {
                return;
            }
        } else {
            create_reg_value(entry);
        }
        old_delete_record(entry);
        if !entry.is_reg_key {
            let _ = std::fs::remove_file(old_disable_path(entry));
        }
        entry.backup_path = Some(String::new());
        entry.disabled = false;
    }
}

fn old_still_exists(entry: &StartupEntryBase) -> bool {
    let store_path = if entry.is_reg_key {
        REGISTRY_DISABLED_KEY_PATH
    } else {
        DRIVE_DISABLED_KEY_PATH
    };
    let Ok(key) = registry_tools::open_registry_key_read(store_path) else {
        return false;
    };
    let wanted = old_disabled_subkey_name(entry).to_lowercase();
    key.enum_keys()
        .flatten()
        .any(|x| x.to_lowercase() == wanted)
}

// ---------------------------------------------------------------------------
// Public entry points (dispatch between old/new schemes + kinds)
// ---------------------------------------------------------------------------

fn remove_registry_value_raw(entry: &StartupEntryBase) -> Result<(), String> {
    if let Some(parent) = &entry.parent_long_name {
        registry_tools::remove_registry_value(parent, entry.entry_long_name.as_deref().unwrap_or(""))
    } else {
        Ok(())
    }
}

pub fn create_reg_value(entry: &StartupEntryBase) {
    if entry.command.as_deref().unwrap_or("").is_empty() {
        return;
    }
    if let Some(parent) = &entry.parent_long_name {
        if let Ok(run_key) = registry_tools::create_sub_key_recursively(parent) {
            let _ = run_key.set_value(
                entry.entry_long_name.as_deref().unwrap_or(""),
                &entry.command.as_deref().unwrap_or("").to_string(),
            );
        }
    }
}

/// `StartupEntryManager.Disable` / `Enable` for Normal entries; sets the
/// stored flag to `disabled`.
pub fn set_disabled(entry: &mut StartupEntryBase, disabled: bool) {
    if entry.disabled == disabled {
        return;
    }
    if is_windows_8_or_newer() {
        new_set_disabled(entry, disabled);
        entry.disabled = disabled;
    } else {
        old_set_disabled(entry, disabled);
    }
}

/// `StartupEntryManager.Delete`.
pub fn delete_entry(entry: &mut StartupEntryBase) {
    if entry.disabled && matches!(entry.kind, StartupKind::Normal) {
        set_disabled(entry, false);
    }
    if entry.is_reg_key {
        if let Some(parent) = &entry.parent_long_name {
            let _ = registry_tools::remove_registry_value(
                parent,
                entry.entry_long_name.as_deref().unwrap_or(""),
            );
        }
    } else if let Some(full) = entry.full_long_name() {
        let _ = std::fs::remove_file(full);
    }
}

/// `StartupEntry.StillExists` for Normal entries.
pub fn still_exists(entry: &StartupEntryBase) -> bool {
    if entry.disabled {
        if is_windows_8_or_newer() {
            return new_still_exists(entry);
        }
        return old_still_exists(entry);
    }
    if !entry.is_reg_key {
        return entry
            .full_long_name()
            .map(|p| Path::new(&p).exists())
            .unwrap_or(false);
    }
    let Some(parent) = &entry.parent_long_name else {
        return false;
    };
    match registry_tools::open_registry_key_read(parent) {
        Ok(key) => reg_get_string_safe(&key, entry.entry_long_name.as_deref())
            .map(|s| !s.is_empty())
            .unwrap_or(false),
        Err(_) => false,
    }
}

/// `StartupEntryManager.CreateBackup`.
pub fn create_backup(entry: &mut StartupEntryBase, backup_path: &str) {
    let entry_long = entry.entry_long_name.as_deref().unwrap_or("");
    let new_path = Path::new(backup_path)
        .join(format!("Startup - {}", entry_long))
        .to_string_lossy()
        .to_string();

    if entry.is_reg_key {
        let command = entry
            .command
            .as_deref()
            .unwrap_or("")
            .replace('\\', "\\\\")
            .replace('"', "\\\"");
        let text = format!(
            "Windows Registry Editor Version 5.00\r\n\r\n[{}]\r\n\"{}\"=\"{}\"\r\n",
            entry.parent_long_name.as_deref().unwrap_or(""),
            entry_long,
            command
        );
        let _ = std::fs::write(format!("{}.reg", new_path), text.as_bytes());
    } else {
        // Bug preserved from the original: `if (!File.Exists(newPath)) File.Delete(newPath);`
        if !Path::new(&new_path).exists() {
            let _ = std::fs::remove_file(&new_path);
        }

        if entry.disabled {
            let disabled_file = old_disable_path(entry);
            if Path::new(&disabled_file).exists() {
                let _ = std::fs::copy(&disabled_file, &new_path);
            }
        } else if let Some(full) = entry.full_long_name() {
            if Path::new(&full).exists() {
                let _ = std::fs::copy(&full, &new_path);
            }
        }
    }
}

/// `StartupEntryManager.SetAllUsers`.
pub fn set_all_users(entry: &mut StartupEntryBase, all_users: bool) {
    if entry.all_users == all_users {
        return;
    }
    let Some(target) = run_locations().into_iter().find(|x| {
        x.is_reg_key == entry.is_reg_key
            && x.is_run_once == entry.is_run_once
            && x.all_users == all_users
            && !x.is_wow
    }) else {
        return;
    };

    let was_disabled = entry.disabled;
    if was_disabled {
        set_disabled(entry, false);
    }

    if entry.is_reg_key {
        if let Some(parent) = &entry.parent_long_name {
            let _ = registry_tools::remove_registry_value(
                parent,
                entry.entry_long_name.as_deref().unwrap_or(""),
            );
        }
    } else if let Some(full) = entry.full_long_name() {
        if Path::new(&full).exists() {
            let new_path = Path::new(&target.path)
                .join(entry.entry_long_name.as_deref().unwrap_or(""))
                .to_string_lossy()
                .to_string();
            let _ = std::fs::remove_file(&new_path);
            let _ = std::fs::rename(&full, &new_path);
        }
    }

    entry.parent_long_name = Some(target.path.clone());
    entry.all_users = all_users;

    if entry.is_reg_key {
        create_reg_value(entry);
    }
    if was_disabled {
        set_disabled(entry, true);
    }
}

fn local_now() -> (i32, i32, i32, i32, i32, i32) {
    #[cfg(windows)]
    {
        let st = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
        (
            st.wYear as i32,
            st.wMonth as i32,
            st.wDay as i32,
            st.wHour as i32,
            st.wMinute as i32,
            st.wSecond as i32,
        )
    }
    #[cfg(not(windows))]
    {
        (1970, 1, 1, 0, 0, 0)
    }
}
