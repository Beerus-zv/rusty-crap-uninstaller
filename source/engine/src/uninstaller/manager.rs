//! Port of `UninstallTools/Uninstaller/UninstallManager.cs`.

use std::path::Path;
use std::time::Duration;

use app_model::entry::ApplicationUninstallerEntry;
use app_model::localisation;
use app_model::uninstaller_type::UninstallerType;
use kloc_tools::extensions::process_ext;
use kloc_tools::tools::guid_tools::GuidBytes;
use kloc_tools::tools::path_tools;
use kloc_tools::tools::process_start_command::ProcessStartCommand;
use kloc_tools::tools::process_tools::{self, SeparateArgsError};
use kloc_tools::string_tools;
use kloc_tools::tools::guid_tools;

use super::process::{self, ShowStyle, SpawnedProcess};
use super::{BulkUninstallConfiguration, BulkUninstallTask, MsiUninstallModes, UninstallError};
use crate::factory::registry_factory::REGISTRY_NAME_DISPLAY_NAME;

pub const SIMULATION_DELAY_MS: u64 = 2500;

/// `Path.GetDirectoryName` returning `""` (not None) for bare file names.
fn dotnet_directory_name(path: &str) -> String {
    let p = path.trim_end_matches(['\\', '/']);
    match p.rfind(['\\', '/']) {
        Some(0) if p.as_bytes().get(1) == Some(&b':') => p[..3].to_string(),
        Some(i) => p[..i].to_string(),
        None => String::new(),
    }
}

/// `Path.GetFileName`.
fn dotnet_file_name(path: &str) -> String {
    let p = path.trim_end_matches(['\\', '/']);
    match p.rfind(['\\', '/']) {
        Some(i) => p[i + 1..].to_string(),
        None => p.to_string(),
    }
}

/// `Path.GetFileNameWithoutExtension`.
fn dotnet_file_name_without_extension(path: &str) -> String {
    let name = dotnet_file_name(path);
    match name.rfind('.') {
        Some(0) => String::new(),
        Some(i) => name[..i].to_string(),
        None => name,
    }
}

/// `Path.GetTempPath`.
fn temp_path() -> String {
    std::env::temp_dir()
        .to_string_lossy()
        .trim_end_matches('\\')
        .to_string()
        + "\\"
}

/// `UninstallManager.Rename`.
pub fn rename(entry: &ApplicationUninstallerEntry, new_name: &str) -> bool {
    if new_name.is_empty() {
        return false;
    }
    let invalid = string_tools::invalid_path_chars();
    if new_name.chars().any(|c| invalid.contains(&c)) {
        return false;
    }
    let Some(key) = entry.open_reg_key_writable(true) else {
        return false;
    };
    if key.set_value(REGISTRY_NAME_DISPLAY_NAME, &new_name).is_err() {
        return false;
    }
    true
}

/// `UninstallManager.CreateBulkUninstallTask`.
pub fn create_bulk_uninstall_task(
    targets: Vec<std::sync::Arc<super::BulkUninstallEntry>>,
    configuration: BulkUninstallConfiguration,
) -> std::sync::Arc<BulkUninstallTask> {
    BulkUninstallTask::new(targets, configuration)
}

/// `UninstallManager.RunUninstaller(entry)`.
pub fn run_uninstaller(
    entry: &ApplicationUninstallerEntry,
) -> Result<Option<SpawnedProcess>, UninstallError> {
    run_uninstaller_with(entry, false, false, false)
}

/// `UninstallManager.RunUninstaller(entry, silentIfAvailable, simulate, safeMode)`.
pub fn run_uninstaller_with(
    entry: &ApplicationUninstallerEntry,
    silent_if_available: bool,
    simulate: bool,
    safe_mode: bool,
) -> Result<Option<SpawnedProcess>, UninstallError> {
    let mut start_info: Option<(String, String, ShowStyle)> = None;
    let mut fall_back: Option<String> = None;

    if silent_if_available && entry.quiet_uninstall_possible() {
        // Use supplied quiet uninstaller if any
        let quiet = entry.quiet_uninstall_string.as_deref();
        match quiet {
            None => {
                return Err(UninstallError::Format(
                    "Value cannot be null.".to_string(),
                ));
            }
            Some(cmd_str) => match process_tools::separate_args_from_command(cmd_str) {
                Ok(ProcessStartCommand {
                    file_name,
                    arguments,
                }) => {
                    let style = if quiet_uninstaller_is_cli(entry) {
                        ShowStyle::Minimized
                    } else {
                        ShowStyle::Normal
                    };
                    start_info = Some((file_name, arguments, style));
                }
                Err(SeparateArgsError::Format(_)) => {
                    fall_back = Some(cmd_str.to_string());
                }
                Err(e) => {
                    return Err(UninstallError::Format(e.to_string()));
                }
            },
        }
    } else if entry.uninstall_possible() {
        // Fall back to the non-quiet uninstaller
        let uninstall = entry.uninstall_string();
        match process_tools::separate_args_from_command(uninstall) {
            Ok(ProcessStartCommand {
                file_name,
                mut arguments,
            }) => {
                let mut file_name = file_name;
                if entry.uninstaller_kind == UninstallerType::Nsis && !safe_mode {
                    update_nsis_start_info(&mut file_name, &mut arguments, &entry.display_name())?;
                }
                start_info = Some((file_name, arguments, ShowStyle::Normal));
            }
            Err(SeparateArgsError::Format(_)) => {
                fall_back = Some(uninstall.to_string());
            }
            Err(e) => {
                return Err(UninstallError::Format(e.to_string()));
            }
        }
    } else {
        return Err(UninstallError::NoWayToUninstall);
    }

    if simulate {
        std::thread::sleep(Duration::from_millis(SIMULATION_DELAY_MS));
        return Ok(None);
    }

    if let Some(fb) = fall_back {
        return process::shell_execute_start_raw(&fb)
            .map(Some)
            .map_err(|e| UninstallError::Format(e.to_string()));
    }

    if let Some((file_name, arguments, style)) = start_info {
        return process::shell_execute_start(&file_name, &arguments, style)
            .map(Some)
            .map_err(|e| UninstallError::Format(e.to_string()));
    }

    Err(UninstallError::NoWayToUninstall)
}

/// `UninstallManager.QuietUninstallerIsCLI`.
pub fn quiet_uninstaller_is_cli(entry: &ApplicationUninstallerEntry) -> bool {
    if !entry.quiet_uninstall_possible() {
        return false;
    }
    match entry.uninstaller_kind {
        UninstallerType::PowerShell
        | UninstallerType::Steam
        | UninstallerType::WindowsFeature
        | UninstallerType::WindowsUpdate
        | UninstallerType::StoreApp
        | UninstallerType::Oculus => true,
        _ => {
            let q = entry.quiet_uninstall_string.as_deref().unwrap_or("");
            q.get(..4)
                .map(|s| s.eq_ignore_ascii_case("cmd "))
                .unwrap_or(false)
                || q.to_lowercase().contains("cmd.exe")
        }
    }
}

/// `UninstallManager.UpdateNsisStartInfo`.
fn update_nsis_start_info(
    file_name: &mut String,
    arguments: &mut String,
    entry_name: &str,
) -> Result<(), UninstallError> {
    let dir_name = dotnet_file_name(&dotnet_directory_name(file_name));
    if !arguments.is_empty()
        || !dotnet_file_name_without_extension(file_name)
            .to_lowercase()
            .contains("uninst")
        || dir_name.eq_ignore_ascii_case("uninstall")
    {
        return Ok(());
    }

    let mut new_name = path_tools::sanitize_file_name(entry_name);
    if new_name.chars().count() > 8 {
        new_name = new_name.chars().take(8).collect();
    }
    new_name.push('_');
    new_name.push_str(&dotnet_file_name(file_name));

    let original_directory = dotnet_directory_name(file_name)
        .trim_end_matches('\\')
        .to_string();
    *arguments = format!("_?={original_directory}");

    let temp = format!("{}{}", temp_path(), new_name);
    std::fs::copy(file_name.as_str(), &temp)
        .map_err(|e| UninstallError::Io(e.to_string()))?;
    *file_name = temp;
    Ok(())
}

/// `UninstallManager.GetMsiString`.
pub fn get_msi_string(
    bundle_provider_key: &GuidBytes,
    mode: MsiUninstallModes,
) -> Result<String, UninstallError> {
    if *bundle_provider_key == guid_tools::EMPTY {
        return Ok(String::new());
    }
    let b = kloc_tools::io::msi_tools::guid_to_b_string(bundle_provider_key);
    Ok(match mode {
        MsiUninstallModes::InstallModify => format!("MsiExec.exe /I{b}"),
        MsiUninstallModes::QuietUninstall => {
            format!("MsiExec.exe /qb /X{b} REBOOT=ReallySuppress /norestart")
        }
        MsiUninstallModes::Uninstall => format!("MsiExec.exe /X{b}"),
    })
}

/// `UninstallManager.UninstallUsingMsi`.
pub fn uninstall_using_msi(
    entry: &ApplicationUninstallerEntry,
    mode: MsiUninstallModes,
    simulate: bool,
) -> Result<i32, UninstallError> {
    let uninstall_path = get_msi_string(&entry.bundle_provider_key, mode)?;
    if uninstall_path.is_empty() {
        return Ok(-1);
    }
    let cmd = process_tools::separate_args_from_command(&uninstall_path)
        .map_err(|e| UninstallError::Format(e.to_string()))?;
    if simulate {
        std::thread::sleep(Duration::from_millis(SIMULATION_DELAY_MS));
        return Ok(0);
    }
    let command = process::build_command(&cmd.file_name, &cmd.arguments);
    process_ext::start_and_wait(command)
        .map_err(|e| UninstallError::Format(e.to_string()))
}

/// `UninstallManager.Modify`.
pub fn modify(
    entry: &ApplicationUninstallerEntry,
    simulate: bool,
) -> Result<i32, UninstallError> {
    let modify_path = match entry.modify_path() {
        Some(p) if !p.is_empty() => p.to_string(),
        _ => return Ok(-1),
    };
    let cmd = process_tools::separate_args_from_command(&modify_path)
        .map_err(|e| UninstallError::Format(e.to_string()))?;
    if simulate {
        std::thread::sleep(Duration::from_millis(SIMULATION_DELAY_MS));
        return Ok(0);
    }
    let command = process::build_command(&cmd.file_name, &cmd.arguments);
    process_ext::start_and_wait(command)
        .map_err(|e| UninstallError::Format(e.to_string()))
}

/// Keeps `Path` imported for the `SubPathIsInsideBasePath`-style helpers
/// expected by junk scanners built on top of this module.
#[allow(dead_code)]
pub(crate) fn path_exists(path: &str) -> bool {
    Path::new(path).exists()
}

// Reference `localisation` so the module stays linked when only tests read
// the constants; the manager itself uses them through `UninstallError`.
#[allow(dead_code)]
fn noway_message() -> &'static str {
    localisation::UNINSTALL_ERROR_NOWAYTOUNINSTALL
}
