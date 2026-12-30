//! Thin Win32 process helpers backing the uninstaller engine.
//!
//! The C# code uses `System.Diagnostics.Process` throughout; this module
//! exposes the same surface (pid, exit code, priority class, child processes,
//! image path, command line, main window handle) on top of the `windows`
//! crate and `std::process`.

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;

use kloc_tools::tools::process_tools;
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, INVALID_HANDLE_VALUE};
use windows::Win32::System::Threading::{
    BELOW_NORMAL_PRIORITY_CLASS, GetExitCodeProcess, GetProcessIoCounters, GetProcessTimes,
    IO_COUNTERS, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW, SetPriorityClass,
};
use windows::Win32::UI::Shell::{SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
use windows::core::PWSTR;

const SW_SHOWNORMAL: i32 = 1;
const SW_SHOWMINNOACTIVE: i32 = 7;

fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

/// Minimal owned process handle. Mirrors the pieces of `Process` used by
/// `UninstallManager` / `BulkUninstallEntry`.
#[derive(Debug)]
pub struct SpawnedProcess {
    pid: u32,
    handle: isize,
}

// SAFETY: the raw handle is only used with kernel32 process APIs which are
// thread-safe for query/terminate.
unsafe impl Send for SpawnedProcess {}
unsafe impl Sync for SpawnedProcess {}

impl SpawnedProcess {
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

    /// `Process.SetPriorityClass(BelowNormal)`. Returns whether it stuck.
    pub fn set_priority_below_normal(&self) -> bool {
        let Some(h) = self.raw_handle() else {
            return false;
        };
        // SAFETY: handle is a live process handle owned by self.
        unsafe { SetPriorityClass(h, BELOW_NORMAL_PRIORITY_CLASS).is_ok() }
    }

    /// `Process.WaitForExit(timeout)`, in milliseconds.
    pub fn wait_for_exit(&self, timeout_ms: u32) -> bool {
        let Some(h) = self.raw_handle() else {
            return true;
        };
        // SAFETY: handle is a live process handle owned by self.
        let r = unsafe { windows::Win32::System::Threading::WaitForSingleObject(h, timeout_ms) };
        r == windows::Win32::Foundation::WAIT_OBJECT_0
    }

    /// `Process.HasExited` (checked with a zero-timeout wait).
    pub fn has_exited(&self) -> bool {
        if self.handle == 0 {
            return !process_exists(self.pid);
        }
        self.wait_for_exit(0)
    }

    /// `Process.ExitCode` (sign-extended from the Win32 DWORD like .NET).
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

    /// `Process.WaitForExit()` without timeout.
    pub fn wait(&self) {
        while !self.wait_for_exit(1000) {}
    }

    /// `Process.GetChildProcesses()` (direct children, like the WMI query).
    pub fn get_child_processes(&self) -> Vec<u32> {
        process_tools::get_child_processes(self.pid)
    }

    /// `Process.Kill()`.
    pub fn kill(&self) {
        let _ = process_tools::kill_process_and_child_processes(self.pid);
    }
}

impl Drop for SpawnedProcess {
    fn drop(&mut self) {
        if self.handle != 0 {
            // SAFETY: handle is owned exclusively by this SpawnedProcess.
            unsafe {
                let _ = CloseHandle(HANDLE(self.handle as *mut core::ffi::c_void));
            }
            self.handle = 0;
        }
    }
}

/// Tunable window style for the shell-execute launch path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShowStyle {
    Normal,
    Minimized,
}

/// `Process.Start(new ProcessStartInfo { FileName, Arguments, UseShellExecute = true })`.
/// Equivalent to `ShellExecuteExW` with `SEE_MASK_NOCLOSEPROCESS`.
pub fn shell_execute_start(
    file_name: &str,
    arguments: &str,
    style: ShowStyle,
) -> Result<SpawnedProcess, std::io::Error> {
    let file_w = wide(file_name);
    let args_w = if arguments.is_empty() {
        None
    } else {
        Some(wide(arguments))
    };

    // SAFETY: all pointers refer to NUL-terminated buffers that outlive the
    // call; info is zeroed and cbSize set; hProcess is closed by the caller
    // through SpawnedProcess.
    unsafe {
        let mut info = SHELLEXECUTEINFOW {
            cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS,
            lpFile: windows::core::PCWSTR(file_w.as_ptr()),
            lpParameters: match &args_w {
                Some(a) => windows::core::PCWSTR(a.as_ptr()),
                None => windows::core::PCWSTR::null(),
            },
            nShow: match style {
                ShowStyle::Normal => SW_SHOWNORMAL,
                ShowStyle::Minimized => SW_SHOWMINNOACTIVE,
            },
            ..Default::default()
        };
        if let Err(e) = ShellExecuteExW(&mut info) {
            return Err(std::io::Error::from_raw_os_error(e.code().0));
        }
        let pid = if info.hProcess.is_invalid() || info.hProcess == INVALID_HANDLE_VALUE {
            0
        } else {
            // SAFETY: GetProcessId is in Win32::System::Threading.
            windows::Win32::System::Threading::GetProcessId(info.hProcess)
        };
        Ok(SpawnedProcess::from_handle_pid(pid, info.hProcess))
    }
}

/// `Process.Start(new ProcessStartInfo(fallBack) { UseShellExecute = true })`.
pub fn shell_execute_start_raw(command: &str) -> Result<SpawnedProcess, std::io::Error> {
    shell_execute_start(command, "", ShowStyle::Normal)
}

/// Build a `std::process::Command` from a filename + raw arguments string,
/// mirroring `ProcessStartInfo` with `UseShellExecute = false`.
pub fn build_command(file_name: &str, arguments: &str) -> std::process::Command {
    let mut cmd = std::process::Command::new(file_name);
    if !arguments.is_empty() {
        cmd.raw_arg(arguments);
    }
    cmd
}

/// `Process.GetProcessesByName(name)`: pids only.
pub fn get_processes_by_name(process_name: &str) -> Vec<u32> {
    process_tools::get_processes_by_name(process_name)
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

/// `Process.MainModule.FileName` via `QueryFullProcessImageNameW`.
pub fn main_module_file_name(pid: u32) -> Option<String> {
    // SAFETY: access handle is closed before return; buffer length is updated.
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = vec![0u16; 32768];
        let mut len = buf.len() as u32;
        let r = QueryFullProcessImageNameW(
            h,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(h);
        r.ok()?;
        Some(String::from_utf16_lossy(&buf[..len as usize]))
    }
}

/// `ProcessExtensions.GetCommandLine`: `MainModule.FileName + " " + CommandLine + " "`.
/// Reads the command line with `NtQueryInformationProcess(ProcessCommandLineInformation)`
/// (class 60) instead of WMI.
pub fn get_command_line(pid: u32) -> Option<String> {
    let main = main_module_file_name(pid)?;
    let cmd = query_command_line(pid).unwrap_or_default();
    Some(format!("{main} {cmd} "))
}

pub(crate) fn query_command_line(pid: u32) -> Option<String> {
    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn NtQueryInformationProcess(
            process_handle: HANDLE,
            process_information_class: u32,
            process_information: *mut core::ffi::c_void,
            process_information_length: u32,
            return_length: *mut u32,
        ) -> i32;
    }
    const PROCESS_COMMAND_LINE_INFORMATION: u32 = 60;
    const STATUS_INFO_LENGTH_MISMATCH: i32 = 0xC000_0004u32 as i32;

    // SAFETY: handle closed before return; buffer is sized from the first
    // query's return length and aligned for UNICODE_STRING.
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut needed: u32 = 0;
        let status = NtQueryInformationProcess(
            h,
            PROCESS_COMMAND_LINE_INFORMATION,
            std::ptr::null_mut(),
            0,
            &mut needed,
        );
        if status != STATUS_INFO_LENGTH_MISMATCH || needed == 0 {
            let _ = CloseHandle(h);
            return None;
        }
        let mut raw: Vec<u64> = vec![0; (needed as usize).div_ceil(8)];
        let mut returned: u32 = 0;
        let status = NtQueryInformationProcess(
            h,
            PROCESS_COMMAND_LINE_INFORMATION,
            raw.as_mut_ptr() as *mut core::ffi::c_void,
            (raw.len() * 8) as u32,
            &mut returned,
        );
        let _ = CloseHandle(h);
        if status < 0 {
            return None;
        }
        // UNICODE_STRING layout: Length(u16), MaximumLength(u16), pad(4 on x64), Buffer(*mut u16)
        let base = raw.as_ptr() as *const u8;
        let length = *(base as *const u16) as usize;
        let buffer = *(base.add(8) as *const *const u16);
        if buffer.is_null() || length == 0 {
            return Some(String::new());
        }
        let slice = std::slice::from_raw_parts(buffer, length / 2);
        Some(String::from_utf16_lossy(slice))
    }
}

/// True if the process has a visible top-level, unowned window, matching
/// `Process.MainWindowHandle != IntPtr.Zero` for the purposes of `SafeGetProcessIds`.
pub fn has_main_window(pid: u32) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{
        GW_OWNER, GetWindow, GetWindowThreadProcessId, IsWindowVisible,
    };
    struct Ctx {
        pid: u32,
        found: bool,
    }
    unsafe extern "system" fn enum_proc(
        hwnd: HWND,
        lparam: windows::Win32::Foundation::LPARAM,
    ) -> windows::core::BOOL {
        // SAFETY: lparam is the stack Ctx passed below for the call duration.
        let ctx = unsafe { &mut *(lparam.0 as *mut Ctx) };
        let mut wpid: u32 = 0;
        // SAFETY: hwnd is supplied by EnumWindows; wpid is a valid out pointer.
        unsafe {
            GetWindowThreadProcessId(hwnd, Some(&mut wpid));
        }
        if wpid == ctx.pid
            && unsafe { IsWindowVisible(hwnd).as_bool() }
            && unsafe { GetWindow(hwnd, GW_OWNER) }
                .map(|h| h.0.is_null())
                .unwrap_or(true)
        {
            ctx.found = true;
            return windows::core::BOOL(0);
        }
        windows::core::BOOL(1)
    }
    let mut ctx = Ctx { pid, found: false };
    // SAFETY: callback and pointer valid for the duration of EnumWindows.
    unsafe {
        let _ = windows::Win32::UI::WindowsAndMessaging::EnumWindows(
            Some(enum_proc),
            windows::Win32::Foundation::LPARAM(&mut ctx as *mut Ctx as isize),
        );
    }
    ctx.found
}

/// CPU time (100ns units, kernel + user) and IO bytes for a pid.
pub fn process_cpu_and_io(pid: u32) -> Option<(u64, u64)> {
    // SAFETY: handle is closed before return; out structs are initialized.
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut creation = Default::default();
        let mut exit = Default::default();
        let mut kernel = Default::default();
        let mut user = Default::default();
        let mut io = IO_COUNTERS::default();
        let times = GetProcessTimes(h, &mut creation, &mut exit, &mut kernel, &mut user);
        let io_ok = GetProcessIoCounters(h, &mut io);
        let _ = CloseHandle(h);
        times.ok()?;
        io_ok.ok()?;
        let cpu = ((kernel.dwHighDateTime as u64) << 32 | kernel.dwLowDateTime as u64)
            + ((user.dwHighDateTime as u64) << 32 | user.dwLowDateTime as u64);
        let bytes = io.ReadTransferCount + io.WriteTransferCount + io.OtherTransferCount;
        Some((cpu, bytes))
    }
}

/// `Environment.ProcessorCount` analogue used to turn CPU time deltas into a
/// percentage comparable with the .NET `Process\% Processor Time` counter.
pub fn processor_count() -> u64 {
    std::thread::available_parallelism()
        .map(|n| n.get() as u64)
        .unwrap_or(1)
}
