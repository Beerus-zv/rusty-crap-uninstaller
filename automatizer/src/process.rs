//! Thin Win32 process helpers backing the automatizer.
//!
//! The C# code uses `System.Diagnostics.Process` throughout; this module
//! exposes the same subset (pid, handle, exit state, start time, child
//! processes, image name) on top of the `windows` crate and `kloc-tools`.

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use kloc_tools::tools::process_tools;
use windows::Win32::Foundation::{
    CloseHandle, FILETIME, HANDLE, INVALID_HANDLE_VALUE,
};
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetExitCodeProcess, GetProcessId, GetProcessTimes, OpenProcess,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, WaitForInputIdle,
    WaitForSingleObject,
};
use windows::Win32::UI::Shell::{SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};

const SW_SHOWNORMAL: i32 = 1;
/// Seconds between 1601-01-01 (FILETIME epoch) and 1970-01-01 (Unix epoch).
const FILETIME_UNIX_DIFF_SECS: u64 = 11_644_473_600;

fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

/// Owned process handle mirroring the pieces of `System.Diagnostics.Process`
/// used by the automatizer.
#[derive(Debug)]
pub struct Process {
    pid: u32,
    handle: isize,
}

// SAFETY: the raw handle is only used with kernel32 process APIs which are
// thread-safe for query/wait/terminate.
unsafe impl Send for Process {}
unsafe impl Sync for Process {}

impl Process {
    fn from_handle_pid(pid: u32, handle: HANDLE) -> Self {
        Self {
            pid,
            handle: if handle.is_invalid() || handle == INVALID_HANDLE_VALUE {
                0
            } else {
                handle.0 as isize
            },
        }
    }

    pub fn pid(&self) -> u32 {
        self.pid
    }

    fn raw_handle(&self) -> Option<HANDLE> {
        if self.handle == 0 {
            None
        } else {
            Some(HANDLE(self.handle as *mut core::ffi::c_void))
        }
    }

    /// Opens a handle to an existing process. Mirrors `Process.GetProcessById`.
    pub fn from_pid(pid: u32) -> Result<Self, String> {
        let access = PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION;
        // SAFETY: OpenProcess returns an owned handle passed to Process which
        // closes it on Drop.
        let h = unsafe { OpenProcess(access, false, pid) };
        match h {
            Ok(h) => Ok(Self::from_handle_pid(pid, h)),
            Err(_) => {
                if !process_exists(pid) {
                    Err(format!("Process with an Id of {pid} is not running."))
                } else {
                    Err(format!("Unable to open process {pid}."))
                }
            }
        }
    }

    /// `Process.WaitForExit(timeout)` in milliseconds.
    pub fn wait_for_exit(&self, timeout_ms: u32) -> bool {
        let Some(h) = self.raw_handle() else {
            return !process_exists(self.pid);
        };
        // SAFETY: handle is a live process handle owned by self.
        let r = unsafe { WaitForSingleObject(h, timeout_ms) };
        r == windows::Win32::Foundation::WAIT_OBJECT_0
    }

    /// `Process.WaitForExit()` without timeout.
    pub fn wait(&self) {
        while !self.wait_for_exit(1000) {}
    }

    /// `Process.HasExited`.
    pub fn has_exited(&self) -> bool {
        if self.handle == 0 {
            return !process_exists(self.pid);
        }
        self.wait_for_exit(0)
    }

    /// `Process.ExitCode` (sign-extended from the Win32 DWORD like .NET).
    #[allow(dead_code)] // parity accessor, exercised by unit tests
    pub fn exit_code(&self) -> Option<i32> {
        let h = self.raw_handle()?;
        if !self.wait_for_exit(0) {
            return None;
        }
        let mut code: u32 = 0;
        // SAFETY: handle is live and code points to a valid u32.
        unsafe { GetExitCodeProcess(h, &mut code).ok()? };
        Some(code as i32)
    }

    /// `Process.Kill(true)`.
    pub fn kill_tree(&self) {
        process_tools::kill_process_and_child_processes(self.pid);
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        if self.handle != 0 {
            // SAFETY: handle is owned exclusively by this Process.
            unsafe {
                let _ = CloseHandle(HANDLE(self.handle as *mut core::ffi::c_void));
            }
            self.handle = 0;
        }
    }
}

/// `Process.Start(new ProcessStartInfo { FileName, Arguments, UseShellExecute = true })`.
/// Returns `None` when the shell did not hand back a process handle (C# returns null).
pub fn start_uninstaller(file_name: &str, arguments: &str) -> Result<Option<Process>, String> {
    let file_w = wide(file_name);
    let args_w = if arguments.is_empty() {
        None
    } else {
        Some(wide(arguments))
    };

    // SAFETY: all pointers refer to NUL-terminated buffers that outlive the
    // call; info is zeroed and cbSize set; hProcess is owned by the returned
    // Process and closed on Drop.
    unsafe {
        let mut info = SHELLEXECUTEINFOW {
            cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS,
            lpFile: windows::core::PCWSTR(file_w.as_ptr()),
            lpParameters: match &args_w {
                Some(a) => windows::core::PCWSTR(a.as_ptr()),
                None => windows::core::PCWSTR::null(),
            },
            nShow: SW_SHOWNORMAL,
            ..Default::default()
        };
        if let Err(e) = ShellExecuteExW(&mut info) {
            return Err(std::io::Error::from_raw_os_error(e.code().0).to_string());
        }
        if info.hProcess.is_invalid() || info.hProcess == INVALID_HANDLE_VALUE {
            return Ok(None);
        }
        let pid = GetProcessId(info.hProcess);
        Ok(Some(Process::from_handle_pid(pid, info.hProcess)))
    }
}

/// Snapshot of all live processes: `(pid, exe_name_without_extension)`.
pub fn snapshot_processes() -> Vec<(u32, String)> {
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    let mut out = Vec::new();
    // SAFETY: snapshot handle is closed before return; struct size is set.
    unsafe {
        let Ok(handle) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return out;
        };
        if handle == INVALID_HANDLE_VALUE {
            return out;
        }
        let mut pe = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        if Process32FirstW(handle, &mut pe).is_ok() {
            loop {
                let len = pe
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(pe.szExeFile.len());
                let exe = String::from_utf16_lossy(&pe.szExeFile[..len]);
                let stem = exe
                    .strip_suffix(".exe")
                    .or_else(|| exe.strip_suffix(".EXE"))
                    .unwrap_or(&exe)
                    .to_string();
                out.push((pe.th32ProcessID, stem));
                if Process32NextW(handle, &mut pe).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(handle);
    }
    out
}

/// True if a process with this pid is currently in the snapshot.
pub fn process_exists(pid: u32) -> bool {
    snapshot_processes().iter().any(|(p, _)| *p == pid)
}

/// `Process.GetProcessById(pid).ProcessName` - image stem, empty when gone.
pub fn process_name_by_pid(pid: u32) -> Option<String> {
    snapshot_processes()
        .into_iter()
        .find(|(p, _)| *p == pid)
        .map(|(_, name)| name)
}

/// `Process.GetCurrentProcess().ProcessName`.
pub fn current_process_name() -> String {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned()))
        .unwrap_or_default()
}

/// Process creation time in 100 ns FILETIME ticks (since 1601).
pub fn creation_time_ticks(pid: u32) -> Option<u64> {
    // SAFETY: handle closed before return; out values initialized by API.
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut creation = FILETIME::default();
        let mut exit = FILETIME::default();
        let mut kernel = FILETIME::default();
        let mut user = FILETIME::default();
        let r = GetProcessTimes(h, &mut creation, &mut exit, &mut kernel, &mut user);
        let _ = CloseHandle(h);
        r.ok()?;
        Some(((creation.dwHighDateTime as u64) << 32) | creation.dwLowDateTime as u64)
    }
}

/// C# `Process.StartTime` failure fallback is `DateTime.MinValue`; the
/// `OrderByDescending` treats it as the oldest possible timestamp.
pub fn find_nsis_uninstaller() -> Option<u32> {
    let mut candidates: Vec<(u32, u64)> = Vec::new();
    for (pid, name) in snapshot_processes() {
        if name.chars().count() == 3 && name.ends_with("u_") {
            let ticks = creation_time_ticks(pid).unwrap_or(0);
            candidates.push((pid, ticks));
        }
    }
    // Stable descending sort; ties keep snapshot order like LINQ's stable sort.
    candidates.sort_by(|a, b| b.1.cmp(&a.1));
    candidates.first().map(|(pid, _)| *pid)
}

/// `Application.WaitWhileBusy` -> `_process.WaitForInputIdle(-1)`.
/// Errors (e.g. process already exited) are swallowed like the C# caller.
pub fn wait_for_input_idle(pid: u32) {
    // SAFETY: handle closed before return.
    unsafe {
        let Ok(h) = OpenProcess(
            PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION,
            false,
            pid,
        ) else {
            return;
        };
        let _ = WaitForInputIdle(h, u32::MAX);
        let _ = CloseHandle(h);
    }
}

/// `ProcessTools.GetChildProcesses(pid)`.
pub fn get_child_processes(pid: u32) -> Vec<u32> {
    process_tools::get_child_processes(pid)
}

/// `Process.GetCurrentProcess().StartTime.ToUniversalTime()`.
pub fn current_process_start_time_utc() -> SystemTime {
    // SAFETY: GetCurrentProcess returns a pseudo-handle; FILETIME outs are valid.
    unsafe {
        let mut creation = FILETIME::default();
        let mut exit = FILETIME::default();
        let mut kernel = FILETIME::default();
        let mut user = FILETIME::default();
        if GetProcessTimes(GetCurrentProcess(), &mut creation, &mut exit, &mut kernel, &mut user)
            .is_err()
        {
            return SystemTime::now();
        }
        let ticks = ((creation.dwHighDateTime as u64) << 32) | creation.dwLowDateTime as u64;
        let unix_ticks = ticks.saturating_sub(FILETIME_UNIX_DIFF_SECS * 10_000_000);
        UNIX_EPOCH + Duration::from_nanos(unix_ticks.saturating_mul(100))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn current_process_name_is_nonempty() {
        let name = current_process_name();
        assert!(!name.is_empty());
    }

    #[test]
    fn current_process_exists() {
        assert!(process_exists(std::process::id()));
        assert_eq!(
            process_name_by_pid(std::process::id()).as_deref(),
            Some(current_process_name().as_str())
        );
    }

    #[test]
    fn creation_time_is_in_the_past() {
        let ticks = creation_time_ticks(std::process::id()).expect("own creation time");
        assert!(ticks > 0);
        // 2020-01-01 in FILETIME ticks.
        assert!(ticks > 132_223_104_000_000_000);
    }

    #[test]
    fn start_time_utc_is_in_the_past() {
        let start = current_process_start_time_utc();
        assert!(start <= SystemTime::now());
    }

    #[test]
    fn open_own_process_reports_not_exited() {
        let p = Process::from_pid(std::process::id()).expect("open self");
        assert_eq!(p.pid(), std::process::id());
        assert!(!p.has_exited());
        assert_eq!(p.exit_code(), None);
        assert!(!p.wait_for_exit(0));
    }

    #[test]
    fn opening_dead_pid_fails() {
        // PID 0 is reserved for the idle process and OpenProcess rejects it
        // with ERROR_INVALID_PARAMETER; avoids a recycled child PID masking
        // the dead-process path.
        assert!(Process::from_pid(0).is_err());
    }

    #[test]
    fn wait_for_child_exit() {
        let mut child = std::process::Command::new("cmd")
            .args(["/C", "exit 0"])
            .spawn()
            .expect("spawn cmd");
        let pid = child.id();
        let p = Process::from_pid(pid).expect("open child");
        p.wait();
        assert!(p.has_exited());
        let _ = child.wait();
    }
}
