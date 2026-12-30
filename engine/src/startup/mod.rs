//! Port of `UninstallTools/Startup/*` engine half: factories and managers.

pub mod browser;
pub mod normal;
pub mod service;
pub mod task;

use app_model::entry::ApplicationUninstallerEntry;
use app_model::startup::{StartupEntryBase, StartupKind};
use kloc_tools::tools::{registry_tools, windows_tools};

/// `StartupManager.Factories` in declaration order: Startup commands, Task,
/// Browser Helper Object, Service.
pub fn get_all_startup_items() -> Vec<StartupEntryBase> {
    let mut out = Vec::new();
    out.extend(normal::get_startup_items());
    out.extend(task::get_task_startup_entries());
    out.extend(browser::get_browser_helpers());
    out.extend(service::get_service_entries());
    out
}

/// `StartupManager.AssignStartupEntries`.
pub fn assign_startup_entries(
    all_uninstaller_entries: &mut [ApplicationUninstallerEntry],
    all_startup_entries: &[StartupEntryBase],
) {
    if all_startup_entries.is_empty() {
        return;
    }

    // Snapshot the data that the matching predicate reads, so we can mutate the
    // entries afterwards without borrow conflicts.
    struct EntryInfo {
        display_name_trimmed: String,
        install_location: Option<String>,
        install_valid: bool,
        uninstaller_location: Option<String>,
    }

    let infos: Vec<EntryInfo> = all_uninstaller_entries
        .iter()
        .map(|e| EntryInfo {
            display_name_trimmed: e.display_name_trimmed(),
            install_location: e.install_location().map(str::to_string),
            install_valid: e.is_install_location_valid(),
            uninstaller_location: e.uninstaller_location().map(str::to_string),
        })
        .collect();

    for (idx, uninstaller) in all_uninstaller_entries.iter_mut().enumerate() {
        let me = &infos[idx];
        let positives: Vec<StartupEntryBase> = all_startup_entries
            .iter()
            .filter(|startup| {
                if let Some(trimmed) = &startup.program_name_trimmed {
                    if trimmed.eq_ignore_ascii_case(&me.display_name_trimmed) {
                        return true;
                    }
                }

                let Some(cmd_path) = &startup.command_file_path else {
                    return false;
                };

                if me.install_valid {
                    if let Some(inst_loc) = &me.install_location {
                        if cmd_path
                            .get(..inst_loc.len())
                            .map(|p| p.eq_ignore_ascii_case(inst_loc))
                            .unwrap_or(false)
                        {
                            let more_specific = infos
                                .iter()
                                .filter(|e| e.install_valid)
                                .filter_map(|e| e.install_location.as_deref())
                                .filter(|i| {
                                    cmd_path
                                        .get(..i.len())
                                        .map(|p| p.eq_ignore_ascii_case(i))
                                        .unwrap_or(false)
                                })
                                .any(|i| i.len() > inst_loc.len());
                            if !more_specific {
                                return true;
                            }
                        }
                    }
                }

                if let Some(unin_loc) = &me.uninstaller_location {
                    if !unin_loc.is_empty()
                        && cmd_path
                            .get(..unin_loc.len())
                            .map(|p| p.eq_ignore_ascii_case(unin_loc))
                            .unwrap_or(false)
                    {
                        let more_specific = infos
                            .iter()
                            .filter_map(|e| e.uninstaller_location.as_deref())
                            .filter(|i| !i.is_empty())
                            .filter(|i| {
                                cmd_path
                                    .get(..i.len())
                                    .map(|p| p.eq_ignore_ascii_case(i))
                                    .unwrap_or(false)
                            })
                            .any(|i| i.len() > unin_loc.len());
                        if !more_specific {
                            return true;
                        }
                    }
                }

                false
            })
            .cloned()
            .collect();

        if !positives.is_empty() {
            uninstaller.startup_entries = positives;
        }
    }
}

/// `StartupEntryBase.StillExists()` - dispatches to the concrete entry kind.
pub fn entry_still_exists(entry: &StartupEntryBase) -> bool {
    match &entry.kind {
        StartupKind::Normal => normal::still_exists(entry),
        StartupKind::Browser { .. } => browser::still_exists(entry),
        StartupKind::Service => service::still_exists(entry),
        StartupKind::Task { .. } => task::still_exists(entry),
    }
}

/// `StartupEntryBase.Delete()` - dispatches to the concrete entry kind.
pub fn delete_entry(entry: &mut StartupEntryBase) {
    match &entry.kind {
        StartupKind::Normal => normal::delete_entry(entry),
        StartupKind::Browser { .. } => browser::delete_entry(entry),
        StartupKind::Service => service::delete_entry(entry),
        StartupKind::Task { .. } => task::delete_entry(entry),
    }
}

/// `StartupEntryBase.CreateBackup(string)` - dispatches to the concrete kind.
pub fn create_backup(entry: &mut StartupEntryBase, backup_path: &str) {
    match &entry.kind {
        StartupKind::Normal => normal::create_backup(entry, backup_path),
        StartupKind::Browser { .. } => browser::create_backup(entry, backup_path),
        StartupKind::Service => service::create_backup(entry, backup_path),
        StartupKind::Task { .. } => task::create_backup(entry, backup_path),
    }
}

/// `StartupManager.OpenStartupEntryLocations`.
pub fn open_startup_entry_locations(selection: &[StartupEntryBase]) {
    let has_task = selection
        .iter()
        .any(|x| matches!(x.kind, StartupKind::Task { .. }));
    if has_task {
        let _ = std::process::Command::new("taskschd.msc").spawn();
    }

    let mut reg_opened = false;

    if let Some(entry) = selection
        .iter()
        .find(|x| matches!(x.kind, StartupKind::Browser { .. }))
    {
        if let Some(full) = entry.full_long_name() {
            let _ = registry_tools::open_reg_key_in_regedit(&full);
            reg_opened = true;
        }
    }

    for item in selection {
        let is_reg_key = item.is_reg_key
            && matches!(item.kind, StartupKind::Normal);
        if is_reg_key {
            if !reg_opened {
                if let Some(parent) = &item.parent_long_name {
                    let _ = registry_tools::open_reg_key_in_regedit(parent);
                    reg_opened = true;
                }
            }
        } else if let Some(full) = item.full_long_name() {
            if !full.is_empty() {
                let _ = windows_tools::open_explorer_focused_on_object(&full);
            }
        } else if let Some(cmd) = &item.command_file_path {
            if !cmd.is_empty() {
                let _ = windows_tools::open_explorer_focused_on_object(cmd);
            }
        }
    }
}

/// Fill `Company`, `ProgramNameTrimmed` fields from the executable version
/// info (base class `FillInformationFromFile`).
pub fn fill_information_from_file(entry: &mut StartupEntryBase, command_filename: &str) {
    if !std::path::Path::new(command_filename).exists() {
        return;
    }
    let Ok(info) = crate::win::file_version::get_version_info(command_filename) else {
        return;
    };
    entry.company = info.company_name;

    let file_desc = info
        .file_description
        .as_deref()
        .map(kloc_tools::string_tools::strip_string_from_version_number)
        .filter(|s| !s.is_empty());
    if let Some(desc) = file_desc {
        entry.program_name_trimmed = Some(desc);
    } else {
        entry.program_name_trimmed = match info.product_name.as_deref() {
            Some(p) if !p.is_empty() => Some(p.to_string()),
            _ => entry
                .program_name
                .as_deref()
                .map(kloc_tools::string_tools::strip_string_from_version_number),
        };
    }
}

/// Shared display helper for `Path.GetFileNameWithoutExtension` semantics.
pub(crate) fn file_name_without_extension(name: &str) -> String {
    let file_name = name.rsplit(['\\', '/']).next().unwrap_or(name);
    file_name
        .rsplit_once('.')
        .map(|(base, _)| base.to_string())
        .unwrap_or_else(|| file_name.to_string())
}

/// `Klocman.Resources.CommonStrings.Unknown`.
pub(crate) fn unknown_name() -> &'static str {
    "Unknown"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_name_without_extension_handles_dots() {
        assert_eq!(file_name_without_extension("C:\\x\\app.lnk"), "app");
        assert_eq!(file_name_without_extension("C:\\x\\app.tar.lnk"), "app.tar");
        assert_eq!(file_name_without_extension("plain"), "plain");
    }
}
