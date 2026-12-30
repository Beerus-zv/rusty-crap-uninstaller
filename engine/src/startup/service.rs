//! Port of `UninstallTools/Startup/Service/*`.
//!
//! The original uses `System.Management` (`Win32_Service`). The port reads the
//! same WMI class through `kloc_tools::native::wmi` for enumeration and uses
//! the Service Control Manager for state changes/deletion (same effects as the
//! WMI `ChangeStartMode`/`Delete` methods).

use std::path::Path;

use app_model::localisation;
use app_model::startup::{StartupEntryBase, StartupKind};
use kloc_tools::native::csidl::Csidl;
use kloc_tools::native::wmi::{self, WmiValue};
use kloc_tools::tools::windows_tools;
use kloc_tools::tools::{path_tools, registry_tools, windows_tools as wt};

use crate::startup::fill_information_from_file;

fn wmi_str<'a>(obj: &'a wmi::WmiObject, key: &str) -> Option<&'a str> {
    match obj.get(key) {
        Some(WmiValue::Str(s)) => Some(s.as_str()),
        _ => None,
    }
}

/// `ServiceEntryFactory.GetServiceEntries`.
pub fn get_service_entries() -> Vec<StartupEntryBase> {
    let mut results = Vec::new();
    let Ok(rows) = wmi::query(
        r"root\CIMV2",
        "SELECT * FROM Win32_Service",
        &["ServiceType", "PathName", "Name", "DisplayName"],
    ) else {
        return results;
    };

    let windows_path = windows_tools::get_environment_path(Csidl::Windows);

    for row in rows {
        let Some(service_type) = wmi_str(&row, "ServiceType") else {
            continue;
        };
        if !service_type.contains("Process") {
            continue;
        }
        let Some(filename) = wmi_str(&row, "PathName") else {
            continue;
        };
        if windows_path
            .to_lowercase()
            .chars()
            .collect::<String>()
            .len()
            > 0
            && filename
                .to_lowercase()
                .contains(&windows_path.to_lowercase())
        {
            continue;
        }
        let Some(name) = wmi_str(&row, "Name") else {
            continue;
        };
        let display_name = wmi_str(&row, "DisplayName");
        results.push(new_service_entry(
            name.to_string(),
            display_name.map(str::to_string),
            filename.to_string(),
        ));
    }
    results
}

fn new_service_entry(
    service_name: String,
    display_name: Option<String>,
    command: String,
) -> StartupEntryBase {
    let mut entry = StartupEntryBase::default();
    entry.program_name = Some(service_name);
    entry.entry_long_name = display_name;
    entry.command = Some(command.clone());
    entry.kind = StartupKind::Service;
    entry.parent_short_name = Some(localisation::STARTUP_SHORT_NAME_SERVICE.to_string());
    entry.parent_long_name = Some(localisation::STARTUP_SHORT_NAME_SERVICE.to_string());

    if let Some(pc) = kloc_tools::tools::process_start_command::ProcessStartCommand::try_parse(&command)
    {
        entry.command_file_path = Some(pc.file_name);
    } else if Path::new(&command).exists() {
        entry.command_file_path = Some(command);
    }
    if let Some(cmd) = entry.command_file_path.clone() {
        fill_information_from_file(&mut entry, &cmd);
    }
    entry
}

/// `CheckServiceEnabled`: returns true when the service is NOT in `Auto` start
/// mode (matching the original `GetEnabledState`).
pub fn check_service_enabled(service_name: &str) -> Result<bool, String> {
    #[cfg(windows)]
    {
        use windows::core::PCWSTR;
        use windows::Win32::System::Services::*;

        let wide: Vec<u16> = service_name.encode_utf16().chain(std::iter::once(0)).collect();
        unsafe {
            let scm = OpenSCManagerW(None, None, SC_MANAGER_CONNECT)
                .map_err(|e| e.message().to_string())?;
            let svc = OpenServiceW(scm, PCWSTR(wide.as_ptr()), SERVICE_QUERY_CONFIG)
                .map_err(|e| {
                    let _ = windows::Win32::System::Services::CloseServiceHandle(scm);
                    e.message().to_string()
                })?;

            let mut needed: u32 = 0;
            let _ = QueryServiceConfigW(svc, None, 0, &mut needed);
            let mut buf = vec![0u8; needed.max(1) as usize];
            let cfg = buf.as_mut_ptr() as *mut QUERY_SERVICE_CONFIGW;
            let result = QueryServiceConfigW(svc, Some(cfg), needed, &mut needed);
            let _ = windows::Win32::System::Services::CloseServiceHandle(svc);
            let _ = windows::Win32::System::Services::CloseServiceHandle(scm);
            result.map_err(|e| e.message().to_string())?;
            let start_type = (*cfg).dwStartType;
            Ok(start_type != SERVICE_AUTO_START)
        }
    }
    #[cfg(not(windows))]
    {
        let _ = service_name;
        Err("unsupported".to_string())
    }
}

/// `EnableService(serviceName, newState)`.
pub fn enable_service(service_name: &str, new_state: bool) {
    #[cfg(windows)]
    {
        use windows::core::PCWSTR;
        use windows::Win32::System::Services::*;

        let wide: Vec<u16> = service_name.encode_utf16().chain(std::iter::once(0)).collect();
        unsafe {
            let Ok(scm) = OpenSCManagerW(None, None, SC_MANAGER_CONNECT) else {
                return;
            };
            if let Ok(svc) = OpenServiceW(scm, PCWSTR(wide.as_ptr()), SERVICE_CHANGE_CONFIG) {
                let start_type = if new_state {
                    SERVICE_AUTO_START
                } else {
                    SERVICE_DISABLED
                };
                let _ = ChangeServiceConfigW(
                    svc,
                    ENUM_SERVICE_TYPE::default(),
                    start_type,
                    SERVICE_ERROR::default(),
                    PCWSTR::null(),
                    PCWSTR::null(),
                    None,
                    PCWSTR::null(),
                    PCWSTR::null(),
                    PCWSTR::null(),
                    PCWSTR::null(),
                );
                let _ = CloseServiceHandle(svc);
            }
            let _ = CloseServiceHandle(scm);
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (service_name, new_state);
    }
}

/// `DeleteService`.
pub fn delete_service(service_name: &str) {
    // try { EnableService(serviceName, false); } catch (ManagementException) { }
    enable_service(service_name, false);
    #[cfg(windows)]
    {
        use windows::core::PCWSTR;
        use windows::Win32::System::Services::*;

        let wide: Vec<u16> = service_name.encode_utf16().chain(std::iter::once(0)).collect();
        unsafe {
            let Ok(scm) = OpenSCManagerW(None, None, SC_MANAGER_CONNECT) else {
                return;
            };
            if let Ok(svc) = OpenServiceW(scm, PCWSTR(wide.as_ptr()), 0x0001_0000) {
                let _ = DeleteService(svc);
                let _ = CloseServiceHandle(svc);
            }
            let _ = CloseServiceHandle(scm);
        }
    }
    #[cfg(not(windows))]
    {
        let _ = service_name;
    }
}

pub fn set_disabled(entry: &mut StartupEntryBase, disabled: bool) {
    if let Some(name) = &entry.program_name {
        enable_service(name, !disabled);
    }
}

pub fn delete_entry(entry: &mut StartupEntryBase) {
    if let Some(name) = &entry.program_name {
        delete_service(name);
    }
}

pub fn still_exists(entry: &StartupEntryBase) -> bool {
    entry
        .program_name
        .as_deref()
        .map(|name| check_service_enabled(name).is_ok())
        .unwrap_or(false)
}

pub fn create_backup(entry: &mut StartupEntryBase, backup_path: &str) {
    let program_name = entry.program_name.clone().unwrap_or_default();
    let path = format!(
        r"HKEY_LOCAL_MACHINE\SYSTEM\CurrentControlSet\services\{}",
        program_name
    );
    if registry_tools::open_registry_key_read(&path).is_err() {
        return;
    }
    let full_long = entry.full_long_name().unwrap_or_default();
    let filename = format!("{}.reg", path_tools::sanitize_file_name(&full_long));
    let target = Path::new(backup_path)
        .join(filename)
        .to_string_lossy()
        .to_string();
    let _ = registry_tools::export_registry(&target, &path);
    let _ = wt::get_system_drive();
}
