//! Port of `OculusHelper.OculusManager` (`OculusManager.cs`).

use std::fs;
use std::path::Path;
use std::sync::OnceLock;
use std::time::Duration;

use helper_tools::result_win32::ResultWin32;
use helper_tools::{ExceptionInfo, ExceptionKind, get_system_message, console, to_exception, write_exception_to_log};
use kloc_tools::tools::path_tools::resolve_volume_id_to_path;
use kloc_tools::tools::process_tools::{get_processes_by_name, kill_child_processes};
use serde_json::{Map, Value};
use winreg::RegKey;
use winreg::enums::{HKEY_LOCAL_MACHINE, HKEY_USERS};
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_TIMEOUT};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
    TerminateProcess, WaitForSingleObject,
};

use crate::oculus_app::OculusApp;
use crate::paths::combine;
use crate::service::{ServiceController, ServiceError, ServiceState};

const ERROR_FILE_NOT_FOUND_CODE: u32 = 2;
const ERROR_ACCESS_DENIED_CODE: u32 = 5;

/// Runtime failures surfaced to `Program`, split the same way as the C#
/// `catch (IOException)` and `catch (Exception)` blocks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ManagerError {
    Io(ExceptionInfo),
    Other(ExceptionInfo),
}

static OCULUS_LIBRARY_LOCATIONS: OnceLock<Vec<String>> = OnceLock::new();

fn oculus_library_locations() -> &'static Vec<String> {
    OCULUS_LIBRARY_LOCATIONS.get_or_init(find_oculus_library_locations)
}

/// `Console.WriteLine(ex)` for `SystemException` values caught around registry access.
fn print_exception(error: &std::io::Error) {
    let code = error.raw_os_error().unwrap_or(0);
    let info = to_exception(ResultWin32(code), None, true);
    console::write_line(&info.to_dotnet_string());
}

fn io_error_to_exception(error: &std::io::Error) -> ExceptionInfo {
    let code = error.raw_os_error().unwrap_or(0) as u32;
    let kind = match code {
        2 | 3 => ExceptionKind::FileNotFound,
        ERROR_ACCESS_DENIED_CODE => ExceptionKind::UnauthorizedAccess,
        _ => ExceptionKind::Io,
    };
    let message = get_system_message(ResultWin32(code as i32))
        .or_else(|| Some(error.to_string()));
    ExceptionInfo {
        kind,
        message,
        hresult: 0x8007_0000u32.wrapping_add(code) as i32,
    }
}

fn io_error_to_manager(error: &std::io::Error) -> ManagerError {
    let exception = io_error_to_exception(error);
    if exception.kind == ExceptionKind::UnauthorizedAccess {
        ManagerError::Other(exception)
    } else {
        ManagerError::Io(exception)
    }
}

fn find_oculus_library_locations() -> Vec<String> {
    let mut lib_paths: Vec<String> = Vec::new();

    // Default library is in install dir and is not listed in the Libraries key.
    for software_key in [
        r"SOFTWARE\Oculus VR, LLC\Oculus",
        r"SOFTWARE\WOW6432Node\Oculus VR, LLC\Oculus",
    ] {
        match RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(software_key) {
            Ok(key) => {
                if let Ok(path) = key.get_value::<String, _>("Base") {
                    lib_paths.push(path);
                }
            }
            Err(error) if error.raw_os_error() == Some(ERROR_FILE_NOT_FOUND_CODE as i32) => {}
            Err(error) => print_exception(&error),
        }
    }

    const OCULUS_LIB_PATH: &str = r"Software\Oculus VR, LLC\Oculus\Libraries";

    // Each user can have different libraries set up.
    let users = RegKey::predef(HKEY_USERS);
    let mut user_names: Vec<String> = Vec::new();
    let mut user_enum_failed: Option<std::io::Error> = None;
    for name in users.enum_keys() {
        match name {
            Ok(name) => user_names.push(name),
            Err(error) => {
                user_enum_failed = Some(error);
                break;
            }
        }
    }
    if let Some(error) = user_enum_failed {
        print_exception(&error);
    }

    for user_name in user_names {
        let subkey = combine(&user_name, OCULUS_LIB_PATH);
        match users.open_subkey(&subkey) {
            Ok(key) => {
                let result: std::io::Result<()> = (|| {
                    let mut lib_key_names: Vec<String> = Vec::new();
                    for name in key.enum_keys() {
                        lib_key_names.push(name?);
                    }
                    for lib_key_name in lib_key_names {
                        match key.open_subkey(&lib_key_name) {
                            Ok(lib_key) => {
                                if let Ok(path) = lib_key.get_value::<String, _>("Path") {
                                    lib_paths.push(path);
                                }
                            }
                            Err(error)
                                if error.raw_os_error()
                                    == Some(ERROR_FILE_NOT_FOUND_CODE as i32) => {}
                            Err(error) => return Err(error),
                        }
                    }
                    Ok(())
                })();
                if let Err(error) = result {
                    print_exception(&error);
                }
            }
            Err(error) if error.raw_os_error() == Some(ERROR_FILE_NOT_FOUND_CODE as i32) => {}
            Err(error) => print_exception(&error),
        }
    }

    let mut locations: Vec<String> = Vec::new();
    for path in lib_paths {
        let lowered = path.trim().to_lowercase();
        let resolved = resolve_volume_id_to_path(&lowered);
        if Path::new(&resolved).is_dir() && !locations.contains(&resolved) {
            locations.push(resolved);
        }
    }
    locations
}

/// Scalar/object text as Newtonsoft's `XmlElement.Value` would expose it for
/// one property of the XML produced by `JsonConvert.DeserializeXNode`.
fn xml_text(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Bool(b) => {
            if *b {
                "true".to_string()
            } else {
                "false".to_string()
            }
        }
        Value::Number(n) => n.to_string(),
        Value::Null => String::new(),
        Value::Array(items) => items.iter().map(xml_text).collect(),
        Value::Object(map) => map.values().map(xml_text).collect(),
    }
}

/// `json.Element(name)?.Value`; `None` when the element is absent.
fn element_value(obj: &Map<String, Value>, name: &str) -> Option<String> {
    match obj.get(name)? {
        // An array serialises as repeated sibling elements; Element() returns the first.
        Value::Array(items) => items.first().map(xml_text),
        other => Some(xml_text(other)),
    }
}

fn is_null_or_whitespace(value: &str) -> bool {
    value.chars().all(char::is_whitespace)
}

fn eq_ordinal_ignore_case(a: &str, b: &str) -> bool {
    a.to_uppercase() == b.to_uppercase()
}

fn read_all_text(path: &str) -> std::io::Result<String> {
    let bytes = fs::read(path)?;
    if bytes.starts_with(&[0xFF, 0xFE]) {
        let units: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|chunk| u16::from_le_bytes([chunk[0], chunk[1]]))
            .collect();
        return Ok(String::from_utf16_lossy(&units));
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        let units: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|chunk| u16::from_be_bytes([chunk[0], chunk[1]]))
            .collect();
        return Ok(String::from_utf16_lossy(&units));
    }
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes);
    Ok(String::from_utf8_lossy(bytes).into_owned())
}

/// Lists full paths of files directly in `directory` in OS enumeration order.
fn list_files(directory: &str) -> std::io::Result<Vec<String>> {
    let mut files = Vec::new();
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_file() {
            files.push(path.to_string_lossy().into_owned());
        }
    }
    Ok(files)
}

/// `OculusManager.QueryOculusApps`.
pub fn query_oculus_apps() -> Result<Vec<OculusApp>, ManagerError> {
    let mut apps: Vec<OculusApp> = Vec::new();

    for lib in oculus_library_locations() {
        let software = combine(lib, "Software");
        let manifests = combine(lib, "Manifests");
        if !Path::new(&manifests).is_dir() {
            continue;
        }

        let all_files = list_files(&manifests).map_err(|e| io_error_to_manager(&e))?;
        let json_files: Vec<String> = all_files
            .into_iter()
            .filter(|x| x.to_lowercase().ends_with(".json"))
            .collect();

        for json_file in json_files {
            if !Path::new(&json_file).is_file() {
                continue;
            }

            let text = match read_all_text(&json_file) {
                Ok(text) => text,
                Err(error) => {
                    // C# catches SystemException per file and keeps enumerating.
                    let _ = write_exception_to_log(&io_error_to_exception(&error));
                    continue;
                }
            };

            let value: Value = match serde_json::from_str(&text) {
                Ok(value) => value,
                Err(error) => {
                    // Newtonsoft.Json.JsonException is not a SystemException, so
                    // it escapes the per-file catch and reaches Program.
                    return Err(ManagerError::Other(ExceptionInfo {
                        kind: ExceptionKind::InvalidOperation,
                        message: Some(error.to_string()),
                        hresult: 0x8013_1500u32 as i32,
                    }));
                }
            };
            let Some(obj) = value.as_object() else {
                return Err(ManagerError::Other(ExceptionInfo {
                    kind: ExceptionKind::InvalidOperation,
                    message: Some("Cannot convert JSON to XML".to_string()),
                    hresult: 0x8013_1500u32 as i32,
                }));
            };

            let Some(name) = element_value(obj, "canonicalName") else {
                continue;
            };
            if is_null_or_whitespace(&name) {
                continue;
            }

            let install_loc = combine(&software, &name);
            if !Path::new(&install_loc).is_dir() {
                continue;
            }

            let launch_file = element_value(obj, "launchFile");
            let executable = match launch_file.as_deref() {
                None => None,
                Some(launch) if is_null_or_whitespace(launch) => None,
                Some(launch) => Some(combine(&install_loc, launch)),
            };

            let is_core = match element_value(obj, "isCore") {
                Some(value) => value.eq_ignore_ascii_case("true"),
                None => false,
            };

            apps.push(OculusApp {
                canonical_name: name,
                version: element_value(obj, "version"),
                is_core,
                install_location: install_loc,
                launch_file: executable,
            });
        }
    }

    Ok(apps)
}

/// `OculusManager.RemoveApp(string canonicalName)`.
pub fn remove_app(canonical_name: &str) -> Result<(), ManagerError> {
    console::write_line(&format!(
        "Looking for apps with canonical name: {canonical_name}"
    ));

    let apps: Vec<OculusApp> = query_oculus_apps()?
        .into_iter()
        .filter(|x| eq_ordinal_ignore_case(canonical_name, &x.canonical_name))
        .collect();

    if apps.is_empty() {
        console::write_line("Invalid app name or app can't be uninstalled");
        return Err(ManagerError::Other(ExceptionInfo {
            kind: ExceptionKind::InvalidOperation,
            message: Some(format!(
                "{canonical_name} is not a recognized or allowed app name"
            )),
            hresult: 0x8013_1500u32 as i32,
        }));
    }

    for app in &apps {
        remove_app_instance(app)?;
    }
    Ok(())
}

fn collect_recursive(
    dir: &Path,
    needle_lower: &str,
    want_dirs: bool,
    out: &mut Vec<String>,
) -> std::io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let file_type = entry.file_type()?;
        let file_name = entry.file_name();
        let name_lower = file_name.to_string_lossy().to_lowercase();
        let matches = name_lower.contains(needle_lower);
        if file_type.is_dir() {
            if want_dirs && matches {
                out.push(path.to_string_lossy().into_owned());
            }
            collect_recursive(&path, needle_lower, want_dirs, out)?;
        } else if !want_dirs && matches {
            out.push(path.to_string_lossy().into_owned());
        }
    }
    Ok(())
}

/// `Directory.GetDirectories` / `Directory.GetFiles` with
/// `SearchOption.AllDirectories` and the `*name*` wildcard.
fn collect_paths(root: &str, canonical_name: &str, want_dirs: bool) -> std::io::Result<Vec<String>> {
    let needle_lower = canonical_name.to_lowercase();
    let mut out = Vec::new();
    collect_recursive(Path::new(root), &needle_lower, want_dirs, &mut out)?;
    Ok(out)
}

/// `OculusManager.RemoveApp(OculusApp app)`.
fn remove_app_instance(app: &OculusApp) -> Result<(), ManagerError> {
    close_oculus_client();

    console::write_line(&format!("Removing Oculus app: {}", app.canonical_name));

    for library_location in oculus_library_locations() {
        // Collect paths first to avoid stopping halfway.
        let dirs = collect_paths(library_location, &app.canonical_name, true)
            .map_err(|e| io_error_to_manager(&e))?;
        let files = collect_paths(library_location, &app.canonical_name, false)
            .map_err(|e| io_error_to_manager(&e))?;

        for path in &dirs {
            console::write_line(&format!("Deleting {path}"));
            fs::remove_dir_all(path).map_err(|e| io_error_to_manager(&e))?;
        }

        for path in &files {
            console::write_line(&format!("Deleting {path}"));
            match fs::remove_file(path) {
                Ok(()) => {}
                // File.Delete is a no-op when the file no longer exists.
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(io_error_to_manager(&error)),
            }
        }
    }

    restart_oculus_service();

    console::write_line("Finished");
    Ok(())
}

/// `OculusManager.RestartOculusService`.
fn restart_oculus_service() {
    match try_restart_oculus_service() {
        Ok(()) => {}
        Err(error) => {
            console::write_line(&format!("Restarting Oculus VR Service failed - {error}"));
        }
    }
}

fn try_restart_oculus_service() -> Result<(), ServiceError> {
    // Library service can't be restarted by itself, have to do it through OVRService.
    let controller = ServiceController::new("OVRService");
    if controller.status()? == ServiceState::Stopped {
        return Ok(());
    }
    let status = controller.status()?;
    if status == ServiceState::Running || status == ServiceState::StartPending {
        console::write_line("Stopping Oculus VR Services...");
        controller.stop()?;
    }
    controller.wait_for_status(ServiceState::Stopped, Duration::from_secs(20))?;
    console::write_line("Restarting Oculus VR Services...");
    controller.start()?;
    controller.wait_for_status(ServiceState::Running, Duration::from_secs(20))?;
    Ok(())
}

fn win32_error_code(error: &windows::core::Error) -> u32 {
    let hr = error.code().0 as u32;
    if (hr & 0xFFFF_0000) == 0x8007_0000 {
        hr & 0xFFFF
    } else {
        hr
    }
}

fn win32_error_message(error: &windows::core::Error) -> String {
    let code = win32_error_code(error);
    get_system_message(ResultWin32(code as i32))
        .unwrap_or_else(|| format!("Unknown error (0x{code:08X})"))
}

/// `OculusManager.CloseOculusClient`.
fn close_oculus_client() {
    let pids = get_processes_by_name("OculusClient");
    if pids.is_empty() {
        return;
    }

    console::write_line("Closing Oculus Client...");

    let mut handles: Vec<HANDLE> = Vec::new();
    for pid in pids {
        // SAFETY: OpenProcess either fails (process gone or inaccessible) or
        // returns a handle stored in `handles` and closed before returning.
        let open = unsafe {
            OpenProcess(
                PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
                false,
                pid,
            )
        };
        match open {
            Ok(handle) => {
                // SAFETY: handle is valid until closed below.
                let running = unsafe { WaitForSingleObject(handle, 0) } == WAIT_TIMEOUT;
                if running {
                    kill_process_tree(pid);
                    // SAFETY: handle was opened with PROCESS_TERMINATE.
                    if let Err(error) = unsafe { TerminateProcess(handle, 1) } {
                        console::write_line(&format!(
                            "Failed to kill process OculusClient - {}",
                            win32_error_message(&error)
                        ));
                        console::write_line(
                            "Please close the Oculus Client manually to continue.",
                        );
                    }
                }
                handles.push(handle);
            }
            Err(error) => {
                let code = win32_error_code(&error);
                if code == 87 || code == 1168 {
                    // Process already gone by the time the handle was opened.
                    continue;
                }
                console::write_line(&format!(
                    "Failed to kill process OculusClient - {}",
                    win32_error_message(&error)
                ));
                console::write_line("Please close the Oculus Client manually to continue.");
            }
        }
    }

    console::write_line("Waiting for Oculus Client to close...");

    loop {
        let mut all_exited = true;
        for &handle in &handles {
            // SAFETY: handles remain valid for the duration of this loop.
            if unsafe { WaitForSingleObject(handle, 0) } == WAIT_TIMEOUT {
                all_exited = false;
                break;
            }
        }
        if all_exited {
            break;
        }
        std::thread::sleep(Duration::from_millis(250));
    }

    for handle in handles {
        // SAFETY: every handle in `handles` came from OpenProcess and is closed once.
        unsafe {
            let _ = CloseHandle(handle);
        }
    }
}

/// `Process.Kill(entireProcessTree: true)`: descendants first, then the process.
fn kill_process_tree(pid: u32) {
    kill_child_processes(pid);
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn element_value_matches_newtonsoft_xml_conversion() {
        let value = json!({
            "canonicalName": "com.example.app",
            "version": "1.0",
            "isCore": true,
            "launchFile": null,
            "items": [ {"a": 1}, {"a": 2} ]
        });
        let obj = value.as_object().unwrap();
        assert_eq!(element_value(obj, "canonicalName").as_deref(), Some("com.example.app"));
        assert_eq!(element_value(obj, "version").as_deref(), Some("1.0"));
        assert_eq!(element_value(obj, "isCore").as_deref(), Some("true"));
        assert_eq!(element_value(obj, "launchFile").as_deref(), Some(""));
        assert_eq!(element_value(obj, "missing"), None);
        assert_eq!(element_value(obj, "items").as_deref(), Some("1"));
    }

    #[test]
    fn whitespace_and_case_helpers() {
        assert!(is_null_or_whitespace(" \t\r\n"));
        assert!(!is_null_or_whitespace("x"));
        assert!(eq_ordinal_ignore_case("Com.Example.App", "com.example.app"));
    }
}
