//! Shell integration: open files/folders/URLs, regedit, UAC relaunch and the
//! single-instance mutex (replaces `Process.Start(UseShellExecute=true)` and
//! `Klocman.Tools`/`EntryPoint` helpers).

use std::path::Path;

use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HANDLE};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Shell::{IsUserAnAdmin, ShellExecuteW};
use windows::Win32::UI::WindowsAndMessaging::{SW_SHOWNORMAL, SW_SHOWMINIMIZED};

fn shell_execute(operation: &str, file: &str, params: Option<&str>, show: i32) -> bool {
    let op = HSTRING::from(operation);
    let file_w = HSTRING::from(file);
    let params_w = params.map(HSTRING::from);
    let result = unsafe {
        ShellExecuteW(
            None,
            PCWSTR(op.as_ptr()),
            PCWSTR(file_w.as_ptr()),
            params_w
                .as_ref()
                .map(|p| PCWSTR(p.as_ptr()))
                .unwrap_or(PCWSTR::null()),
            PCWSTR::null(),
            // SHOW_WINDOW_CMD is a newtype around i32 in windows 0.101.
            windows::Win32::UI::WindowsAndMessaging::SHOW_WINDOW_CMD(show),
        )
    };
    // ShellExecuteW returns a value > 32 on success.
    result.0 as isize > 32
}

/// `Process.Start(new ProcessStartInfo(path) { UseShellExecute = true })`.
pub fn open_path(path: &str) -> bool {
    shell_execute("open", path, None, SW_SHOWNORMAL.0)
}

/// Open an HTTP(S) URL in the default browser.
pub fn open_url(url: &str) -> bool {
    open_path(url)
}

/// Open a folder in Explorer, optionally selecting a child object.
pub fn open_folder(path: &str) -> bool {
    if path.is_empty() {
        return false;
    }
    if Path::new(path).exists() && Path::new(path).is_dir() {
        open_path(path)
    } else if Path::new(path).exists() {
        shell_execute(
            "open",
            "explorer.exe",
            Some(&format!("/select,\"{path}\"")),
            SW_SHOWNORMAL.0,
        )
    } else {
        false
    }
}

/// Open a file with its associated application, or fall back to Explorer.
pub fn open_file(path: &str) -> bool {
    if Path::new(path).exists() {
        open_path(path)
    } else {
        false
    }
}

/// Open a registry path in regedit (delegates to the ported helper).
pub fn open_regedit(registry_path: &str) -> bool {
    kloc_tools::tools::registry_tools::open_reg_key_in_regedit(registry_path).is_ok()
}

/// Open a command prompt at the given directory.
pub fn open_console_at(directory: &str) -> bool {
    if directory.is_empty() {
        shell_execute("open", "cmd.exe", None, SW_SHOWMINIMIZED.0)
    } else {
        shell_execute(
            "open",
            "cmd.exe",
            Some(&format!("/K cd /d \"{directory}\"")),
            SW_SHOWMINIMIZED.0,
        )
    }
}

/// `IsUserAnAdmin()`.
pub fn is_admin() -> bool {
    unsafe { IsUserAnAdmin().as_bool() }
}

/// Relaunch the current executable elevated via `runas`.
pub fn relaunch_elevated(args: &[String]) -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let params = args
        .iter()
        .map(|a| {
            if a.contains(' ') {
                format!("\"{a}\"")
            } else {
                a.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(" ");
    shell_execute(
        "runas",
        &exe.to_string_lossy(),
        if params.is_empty() { None } else { Some(&params) },
        SW_SHOWNORMAL.0,
    )
}

/// Held for the process lifetime; dropping releases the single-instance lock.
pub struct SingleInstanceGuard {
    handle: HANDLE,
}

// The mutex handle is only touched during creation and drop.
unsafe impl Send for SingleInstanceGuard {}

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = windows::Win32::Foundation::CloseHandle(self.handle);
        }
    }
}

/// `new Mutex(true, @"Global\BCU-singleinstance", out createdNew)`.
/// Returns `None` when another instance already owns the mutex.
pub fn acquire_single_instance() -> Option<SingleInstanceGuard> {
    unsafe {
        let name = HSTRING::from("Global\\RCU-singleinstance");
        let handle = CreateMutexW(None, true, PCWSTR(name.as_ptr())).ok()?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let _ = windows::Win32::Foundation::CloseHandle(handle);
            None
        } else {
            Some(SingleInstanceGuard { handle })
        }
    }
}
