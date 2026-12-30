//! Port of `UninstallTools/Startup/Browser/*`.

use std::path::Path;

use app_model::localisation;
use app_model::startup::{StartupEntryBase, StartupKind};
use kloc_tools::tools::registry_tools;

use crate::startup::fill_information_from_file;
use crate::startup::normal::reg_get_string_safe;

pub const AUTORUNS_DISABLED_KEY_NAME: &str = "AutorunsDisabled";

const REGISTRY_STARTUP_POINTS: [&str; 2] = [
    r"HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\Browser Helper Objects",
    r"HKEY_LOCAL_MACHINE\SOFTWARE\Wow6432Node\Microsoft\Windows\CurrentVersion\explorer\Browser Helper Objects",
];

const CLSID_PATH: &str = r"HKEY_LOCAL_MACHINE\SOFTWARE\Classes\CLSID";

/// `BrowserEntryFactory.GetBrowserHelpers`.
pub fn get_browser_helpers() -> Vec<StartupEntryBase> {
    let mut out = Vec::new();
    let Ok(clsid_key) = registry_tools::open_registry_key_read(CLSID_PATH) else {
        return out;
    };

    for registry_startup_point in REGISTRY_STARTUP_POINTS {
        let Ok(main_key) = registry_tools::create_sub_key_recursively(registry_startup_point) else {
            continue;
        };
        let is_wow = registry_startup_point
            .to_lowercase()
            .contains("wow6432node");

        gather_from_key(
            &main_key,
            &clsid_key,
            registry_startup_point,
            false,
            is_wow,
            &mut out,
        );

        if let Ok(disabled_key) = main_key.open_subkey(AUTORUNS_DISABLED_KEY_NAME) {
            gather_from_key(
                &disabled_key,
                &clsid_key,
                registry_startup_point,
                true,
                is_wow,
                &mut out,
            );
        }
    }

    out
}

fn gather_from_key(
    working_key: &winreg::RegKey,
    clsid_key: &winreg::RegKey,
    registry_startup_point: &str,
    disabled: bool,
    is_wow: bool,
    out: &mut Vec<StartupEntryBase>,
) {
    let names: Vec<String> = working_key.enum_keys().flatten().collect();
    for registry_key in names {
        let Ok(class_key) = clsid_key.open_subkey(&registry_key) else {
            continue;
        };
        let Some(name) = reg_get_string_safe(&class_key, None) else {
            continue;
        };
        if name.is_empty() {
            continue;
        }

        let command = class_key
            .open_subkey("InProcServer32")
            .or_else(|_| class_key.open_subkey("InProcServer"))
            .ok()
            .and_then(|run_key| reg_get_string_safe(&run_key, None));

        let mut entry = StartupEntryBase::default();
        entry.program_name = Some(name);
        entry.command = command.clone();
        entry.parent_long_name = Some(registry_startup_point.to_string());
        entry.entry_long_name = Some(registry_key);
        entry.disabled = disabled;
        entry.kind = StartupKind::Browser { is_wow };

        entry.command_file_path =
            StartupEntryBase::process_command_string(command.as_deref());
        if let Some(cmd) = entry.command_file_path.clone() {
            fill_information_from_file(&mut entry, &cmd);
        }
        out.push(entry);
    }
}

fn is_wow(entry: &StartupEntryBase) -> bool {
    matches!(entry.kind, StartupKind::Browser { is_wow: true })
}

/// `BrowserHelperEntry.GetRealParentPath(opposite = false)`.
pub fn get_real_parent_path(entry: &StartupEntryBase, opposite: bool) -> String {
    let parent = entry.parent_long_name.clone().unwrap_or_default();
    let use_disabled = if opposite { !entry.disabled } else { entry.disabled };
    if use_disabled {
        Path::new(&parent)
            .join(AUTORUNS_DISABLED_KEY_NAME)
            .to_string_lossy()
            .to_string()
    } else {
        parent
    }
}

pub fn parent_short_name(entry: &StartupEntryBase) -> String {
    format!(
        "{}{}",
        localisation::STARTUP_SHORT_NAME_BROWSER_HELPER,
        if is_wow(entry) { " (Wow)" } else { "" }
    )
}

pub fn set_disabled(entry: &mut StartupEntryBase, disabled: bool) {
    if entry.disabled == disabled {
        return;
    }
    let entry_long = entry.entry_long_name.clone().unwrap_or_default();
    if let (Ok(key), Ok(new_key)) = (
        registry_tools::open_registry_key(&get_real_parent_path(entry, false), true),
        registry_tools::create_sub_key_recursively(&get_real_parent_path(entry, true)),
    ) {
        let _ = registry_tools::move_sub_key(&key, &entry_long, &new_key, &entry_long);
    }
    entry.disabled = disabled;
}

pub fn delete_entry(entry: &mut StartupEntryBase) {
    let parent_path = get_real_parent_path(entry, false);
    let entry_long = entry.entry_long_name.clone().unwrap_or_default();
    if let Ok(key) = registry_tools::open_registry_key(&parent_path, true) {
        let _ = key.delete_subkey(&entry_long);
    }
}

pub fn still_exists(entry: &StartupEntryBase) -> bool {
    let parent_path = get_real_parent_path(entry, false);
    let entry_long = entry.entry_long_name.clone().unwrap_or_default();
    match registry_tools::open_registry_key_read(&parent_path) {
        Ok(key) => key.enum_keys().flatten().any(|n| n == entry_long),
        Err(_) => false,
    }
}

pub fn create_backup(entry: &mut StartupEntryBase, backup_path: &str) {
    let file_name = format!(
        "{} - {}.reg",
        localisation::STARTUP_SHORT_NAME_BROWSER_HELPER,
        entry.program_name.as_deref().unwrap_or("")
    );
    let target = Path::new(backup_path)
        .join(file_name)
        .to_string_lossy()
        .to_string();
    let reg_path = Path::new(&get_real_parent_path(entry, false))
        .join(entry.entry_long_name.as_deref().unwrap_or(""))
        .to_string_lossy()
        .to_string();
    let _ = registry_tools::export_registry(&target, &reg_path);
}
