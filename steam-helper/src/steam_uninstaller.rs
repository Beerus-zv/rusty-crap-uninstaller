//! Port of `SteamHelper.SteamUninstaller` (`SteamUninstaller.cs`).

use std::fs;
use std::path::Path;

use kloc_tools::tools::process_tools;

use crate::misc;
use crate::steam_application_info::SteamApplicationInfo;

pub enum UninstallError {
    Canceled,
    Other(String),
}

pub fn uninstall_steam_app(app_info: &SteamApplicationInfo, silent: bool) -> Result<(), UninstallError> {
    helper_tools::console::write_line(&format!(
        "Uninstalling SteamApp with ID {}{}",
        app_info.app_id,
        if silent { " silently" } else { "" }
    ));
    if silent {
        quiet_uninstall(app_info)
    } else {
        loud_uninstall(app_info)
    }
}

fn loud_uninstall(app_info: &SteamApplicationInfo) -> Result<(), UninstallError> {
    helper_tools::console::write_line(&format!("Running {}", app_info.uninstall_string));
    let (file, args) = misc::separate_args_from_command(Some(&app_info.uninstall_string))
        .map_err(|_| UninstallError::Other("FormatException".to_string()))?;

    // Process.Start(new ProcessStartInfo(file, args) { UseShellExecute = true })
    use std::os::windows::process::CommandExt;
    let mut cmd = std::process::Command::new(&file);
    if !args.is_empty() {
        cmd.raw_arg(&args);
    }
    cmd.spawn()
        .map_err(|e| UninstallError::Other(e.to_string()))?;

    helper_tools::console::write_empty_line();
    helper_tools::console::write_line("To stop waiting for Steam and cancel the operation press any key.");

    while Path::new(&app_info.manifest_path).exists() {
        std::thread::sleep(std::time::Duration::from_millis(400));
        if console_key_available() {
            return Err(UninstallError::Canceled);
        }
    }
    Ok(())
}

fn console_key_available() -> bool {
    use windows::Win32::System::Console::{
        GetNumberOfConsoleInputEvents, GetStdHandle, STD_INPUT_HANDLE,
    };
    unsafe {
        let Ok(handle) = GetStdHandle(STD_INPUT_HANDLE) else {
            return false;
        };
        let mut events = 0u32;
        if GetNumberOfConsoleInputEvents(handle, &mut events).is_ok() {
            events > 0
        } else {
            false
        }
    }
}

fn quiet_uninstall(app_info: &SteamApplicationInfo) -> Result<(), UninstallError> {
    let processes = process_tools::get_processes_by_name("Steam");
    if !processes.is_empty() {
        helper_tools::console::write_line("Killing Steam processes");
        for pid in processes {
            let _ = kloc_tools::extensions::process_ext::kill_pid(pid);
        }
    }

    if let Some(dir) = app_info.download_directory.as_deref() {
        if Path::new(dir).is_dir() {
            helper_tools::console::write_line(&format!("Deleting {dir}"));
            fs::remove_dir_all(dir).map_err(|e| UninstallError::Other(e.to_string()))?;
        }
    }
    if let Some(dir) = app_info.workshop_directory.as_deref() {
        if Path::new(dir).is_dir() {
            helper_tools::console::write_line(&format!("Deleting {dir}"));
            fs::remove_dir_all(dir).map_err(|e| UninstallError::Other(e.to_string()))?;
        }
    }
    if let Some(file) = app_info.workshop_manifest_path.as_deref() {
        if Path::new(file).is_file() {
            helper_tools::console::write_line(&format!("Deleting {file}"));
            fs::remove_file(file).map_err(|e| UninstallError::Other(e.to_string()))?;
        }
    }
    if let Some(dir) = app_info.install_directory.as_deref() {
        if Path::new(dir).is_dir() {
            helper_tools::console::write_line(&format!("Deleting {dir}"));
            fs::remove_dir_all(dir).map_err(|e| UninstallError::Other(e.to_string()))?;
        }
    }
    if Path::new(&app_info.manifest_path).is_file() {
        helper_tools::console::write_line(&format!("Deleting {}", app_info.manifest_path));
        fs::remove_file(&app_info.manifest_path).map_err(|e| UninstallError::Other(e.to_string()))?;
    }
    Ok(())
}
