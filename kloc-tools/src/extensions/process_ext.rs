//! Port of `Klocman.Extensions.ProcessExtensions` (C# `ProcessExtensions.cs`).
//!
//! Child-process lookup in the original first tries WMI
//! (`Win32_Process.ParentProcessID`) and falls back to walking the process
//! list via `ParentProcessUtilities`. Here we use the Toolhelp snapshot API
//! directly: it enumerates parent/child links without COM/WMI overhead and
//! gives the same set.

use std::process::Child;

use crate::extensions::parent_process;

#[cfg(windows)]
mod snap {
    use std::io;

    use windows::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };

    pub struct ProcEntry {
        pub pid: u32,
        pub parent_pid: u32,
        #[allow(dead_code)]
        pub exe_file: String,
    }

    pub fn snapshot() -> io::Result<Vec<ProcEntry>> {
        // SAFETY: standard Toolhelp snapshot; handle is closed before return.
        unsafe {
            let handle = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)
                .map_err(|e| io::Error::from_raw_os_error(e.code().0))?;
            if handle == INVALID_HANDLE_VALUE {
                return Err(io::Error::last_os_error());
            }
            let mut entries = Vec::new();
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
                    entries.push(ProcEntry {
                        pid: pe.th32ProcessID,
                        parent_pid: pe.th32ParentProcessID,
                        exe_file: String::from_utf16_lossy(&pe.szExeFile[..len]),
                    });
                    if Process32NextW(handle, &mut pe).is_err() {
                        break;
                    }
                }
            }
            let _ = CloseHandle(handle);
            Ok(entries)
        }
    }
}

/// Enumerate all descendants of `pid` (children, grandchildren, …).
/// The returned list contains direct children first, then deeper descendants.
pub fn get_child_process_ids(pid: u32) -> Vec<u32> {
    let Ok(entries) = snap::snapshot() else {
        return Vec::new();
    };
    let mut results: Vec<u32> = Vec::new();
    let mut frontier: Vec<u32> = vec![pid];
    while !frontier.is_empty() {
        let mut next: Vec<u32> = Vec::new();
        for e in &entries {
            if frontier.contains(&e.parent_pid) && e.pid != pid && !results.contains(&e.pid) {
                results.push(e.pid);
                next.push(e.pid);
            }
        }
        frontier = next;
    }
    results
}

/// Kill one process by pid.
pub fn kill_pid(pid: u32) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Threading::{OpenProcess, TerminateProcess, PROCESS_TERMINATE};
        // SAFETY: minimal rights, handle closed on both paths.
        unsafe {
            let h = OpenProcess(PROCESS_TERMINATE, false, pid)
                .map_err(|e| std::io::Error::from_raw_os_error(e.code().0))?;
            let r = TerminateProcess(h, 1);
            let _ = CloseHandle(h);
            r.map_err(|e| std::io::Error::from_raw_os_error(e.code().0))
        }
    }
    #[cfg(not(windows))]
    {
        let _ = pid;
        Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "kill_pid requires Windows",
        ))
    }
}

/// Kill `pid` and optionally all its children.
/// Only the main process error is propagated; child failures are ignored
/// (matches C# `Kill(this Process pr, bool killChildren)`).
pub fn kill_process_tree(pid: u32, kill_children: bool) -> std::io::Result<()> {
    if kill_children {
        for cp in get_child_process_ids(pid) {
            let _ = kill_pid(cp);
        }
    }
    kill_pid(pid)
}

/// `ProcessExtensions.StartAndWait`: start `cmd`, wait for exit, then keep
/// waiting until all descendants have exited; returns the main exit code.
pub fn start_and_wait(mut cmd: std::process::Command) -> std::io::Result<i32> {
    let mut child: Child = cmd.spawn()?;
    let pid = child.id();
    let status = child.wait()?;
    loop {
        let children = get_child_process_ids(pid);
        if children.is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    Ok(status.code().unwrap_or(-1))
}

/// `ProcessExtensions.GetCommandLine` WMI query is COM-heavy; the TI
/// helper here reads the command line of a process through NtQueryInformation
/// is out of scope for wave 0. This function exposes the raw WMI-shaped
/// string concatenation used by the original:
/// `"<MainModule> " + CommandLine + " "` per row.
pub fn format_command_line(main_module: &str, command_lines: &[&str]) -> String {
    let mut out = String::from(main_module);
    out.push(' ');
    for line in command_lines {
        out.push_str(line);
        out.push(' ');
    }
    out
}

/// Parent PID helper re-exported for callers that used `ParentProcessUtilities`.
pub fn get_parent_pid() -> std::io::Result<u32> {
    parent_process::get_parent_process_id()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_command_line_matches_original() {
        assert_eq!(format_command_line("a.exe", &["x", "y"]), "a.exe x y ");
        assert_eq!(format_command_line("a.exe", &[]), "a.exe ");
    }

    #[test]
    fn children_of_self_is_ok() {
        // Must not panic and must not include self.
        let me = std::process::id();
        let kids = get_child_process_ids(me);
        assert!(!kids.contains(&me));
    }

    #[test]
    fn start_and_wait_returns_exit_code() {
        let mut cmd = std::process::Command::new("cmd.exe");
        cmd.args(["/C", "exit 7"]);
        // INFALLIBLE: cmd.exe is present and exits with code 7.
        assert_eq!(start_and_wait(cmd).unwrap(), 7);
    }
}
