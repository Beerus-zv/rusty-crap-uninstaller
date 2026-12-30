//! Port of `Klocman.Tools.ProcessTools` (C# `Tools/ProcessTools.cs`).
//!
//! Only the non-UI, non-reflective surface is ported: argument separation,
//! child-process lookup/killing, process-by-name kill, foreground window
//! showing. `SetDefaultCulture` (reflection on private BCL fields) and
//! `GetIconFromEntryExe` (WinForms/GDI) are not applicable to the Rust port.

use std::fmt;

use super::process_start_command::ProcessStartCommand;

pub const ERROR_SEPARATE_ARGS_EMPTY: &str = "File name can't be empty.";
pub const ERROR_SEPARATE_ARGS_MISSING_QUOTATION: &str = "Ending quotation mark is missing.";
pub const ERROR_SEPARATE_ARGS_NO_DOT: &str =
    "File name must contain an extension separated by a dot.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SeparateArgsError {
    Null,
    Empty(String),
    Format(String),
}

impl fmt::Display for SeparateArgsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SeparateArgsError::Null => write!(f, "Value cannot be null."),
            SeparateArgsError::Empty(m) | SeparateArgsError::Format(m) => write!(f, "{m}"),
        }
    }
}

impl std::error::Error for SeparateArgsError {}

/// `Path.GetInvalidFileNameChars()` on Windows plus `,` and `;`.
/// .NET returns `"<>|:*?\/\0` and U+0001..U+001F.
fn invalid_command_chars() -> Vec<char> {
    let mut v: Vec<char> = vec![
        '"', '<', '>', '|', ':', '*', '?', '\\', '/', '\0', ',', ';',
    ];
    for c in '\u{0001}'..='\u{001F}' {
        v.push(c);
    }
    v
}

fn invalid_without_backslash() -> Vec<char> {
    invalid_command_chars()
        .into_iter()
        .filter(|&c| c != '\\')
        .collect()
}

fn index_of_from(chars: &[char], needle: char, start: usize) -> i32 {
    if start >= chars.len() {
        return -1;
    }
    match chars[start..].iter().position(|&c| c == needle) {
        Some(i) => (start + i) as i32,
        None => -1,
    }
}

fn index_of_str(chars: &[char], needle: &str, start: usize) -> i32 {
    let n: Vec<char> = needle.chars().collect();
    if n.is_empty() || chars.len() < n.len() {
        return -1;
    }
    let mut i = start;
    while i + n.len() <= chars.len() {
        if chars[i..i + n.len()] == n[..] {
            return i as i32;
        }
        i += 1;
    }
    -1
}

fn last_index_of(chars: &[char], needle: char, start: i32) -> i32 {
    if start < 0 || chars.is_empty() {
        return -1;
    }
    let start = (start as usize).min(chars.len() - 1);
    chars[..=start].iter().rposition(|&c| c == needle).map(|i| i as i32).unwrap_or(-1)
}

fn index_of_any_from(chars: &[char], set: &[char], start: usize) -> i32 {
    if start >= chars.len() {
        return -1;
    }
    chars[start..]
        .iter()
        .position(|c| set.contains(c))
        .map(|i| (start + i) as i32)
        .unwrap_or(-1)
}

fn index_of_any_count(chars: &[char], set: &[char], start: usize, count: usize) -> i32 {
    if count == 0 || start >= chars.len() {
        return -1;
    }
    let end = (start + count).min(chars.len());
    chars[start..end]
        .iter()
        .position(|c| set.contains(c))
        .map(|i| (start + i) as i32)
        .unwrap_or(-1)
}

/// `ProcessTools.SeparateArgsFromCommand`.
pub fn separate_args_from_command(full_command: &str) -> Result<ProcessStartCommand, SeparateArgsError> {
    let full_command = full_command.trim();
    if full_command.is_empty() {
        return Err(SeparateArgsError::Empty(ERROR_SEPARATE_ARGS_EMPTY.to_string()));
    }

    let chars: Vec<char> = full_command.chars().collect();
    let invalid = invalid_command_chars();

    let first_dot = index_of_from(&chars, '.', 0);
    if first_dot < 0 {
        return separate_non_dotted(&chars, &invalid);
    }

    // Check if the path is in format: ExecutableName C:\Argname.exe
    {
        let path_root = index_of_str(&chars, ":\\", 0);
        let first_space = index_of_from(&chars, ' ', 0);
        if first_space >= 0 && first_space < path_root {
            let filename_breaker = index_of_any_count(
                &chars,
                &invalid,
                0,
                (path_root - 1).max(0) as usize,
            );
            if filename_breaker < 0 {
                let slash_index = index_of_from(&chars, '\\', 0);
                if slash_index >= 0 && slash_index > path_root {
                    let root_space = last_index_of(&chars, ' ', path_root);
                    let file: String = chars[..root_space.max(0) as usize].iter().collect();
                    let args: String = chars[root_space.max(0) as usize..].iter().collect();
                    return Ok(ProcessStartCommand::with_args(
                        file.trim_end(),
                        args,
                    ));
                }
            }
        }
    }

    // Check if the path is contained inside of quotation marks.
    let mut path_end = if first_dot > 0 {
        chars[..first_dot as usize]
            .iter()
            .position(|&c| c == '"')
            .map(|i| i as i32)
            .unwrap_or(-1)
    } else {
        -1
    };
    if path_end >= 0 {
        path_end = index_of_from(&chars, '"', path_end as usize + 1);
        if path_end < 0 {
            return Err(SeparateArgsError::Format(
                ERROR_SEPARATE_ARGS_MISSING_QUOTATION.to_string(),
            ));
        }
        path_end += 1;
    }

    // If quotation marks were missing, check for any invalid characters after last dot
    if path_end < 0 {
        let mut end_index: usize = 0;
        loop {
            let dot = index_of_from(&chars, '.', end_index);
            if dot < 0 {
                break;
            }
            let dot_u = dot as usize;
            let mut filename_breaker = index_of_any_from(&chars, &invalid, dot_u);
            let space = index_of_from(&chars, ' ', dot_u);
            if filename_breaker < 0 {
                if space < 0 {
                    break;
                }
                filename_breaker = space;
            }

            let dash = index_of_from(&chars, '\\', dot_u);
            if filename_breaker < dash || dash < 0 {
                path_end = if space < 0 { filename_breaker } else { space };
                break;
            }

            let next_start = filename_breaker as usize + 1;
            let next_breaker = index_of_any_from(&chars, &invalid, next_start);
            let next_dash = index_of_from(&chars, '\\', next_start);

            if next_breaker > 0 && (next_dash < 0 || next_breaker < next_dash) {
                let next_dot = index_of_from(&chars, '.', next_start);
                if next_dot < 0 || next_breaker < next_dot {
                    path_end = if space < 0 { filename_breaker } else { space };
                    break;
                }
            }

            end_index = dash as usize;
        }
    }

    Ok(separate_command(&chars, path_end))
}

fn separate_command(chars: &[char], split_index: i32) -> ProcessStartCommand {
    let len = chars.len() as i32;
    let (filename, args) = if split_index < 0 || split_index >= len {
        (chars.iter().collect::<String>(), String::new())
    } else {
        let idx = split_index as usize;
        let file: String = chars[..idx].iter().collect();
        let rest: String = chars[idx..].iter().collect();
        (file.trim_end().to_string(), rest.trim_start().to_string())
    };
    let filename = filename.trim().trim_matches('"').to_string();
    ProcessStartCommand::with_args(filename, args)
}

fn separate_non_dotted(
    chars: &[char],
    _invalid: &[char],
) -> Result<ProcessStartCommand, SeparateArgsError> {
    let path_root = index_of_str(chars, ":\\", 0);
    let mut path_root_end: usize = if path_root < 0 { 0 } else { path_root as usize + 2 };

    let break_chars = invalid_without_backslash();

    if path_root_end > 0
        && index_of_any_count(chars, &break_chars, 0, path_root_end - 2) >= 0
    {
        path_root_end = 0;
    }
    let break_index = index_of_any_from(chars, &break_chars, path_root_end);

    if break_index < 0 {
        let full: String = chars.iter().collect();
        return Ok(ProcessStartCommand::new(full.trim_matches('"')));
    }

    if break_index > 0 && chars[break_index as usize - 1] == ' ' {
        let split = break_index as usize;
        let file: String = chars[..split - 1].iter().collect();
        let args: String = chars[split..].iter().collect();
        return Ok(ProcessStartCommand::with_args(
            file.trim_end(),
            args,
        ));
    }

    let full: String = chars.iter().collect();
    Err(SeparateArgsError::Format(format!(
        "{ERROR_SEPARATE_ARGS_NO_DOT}\n{full}"
    )))
}

/// `ProcessTools.Is64BitProcess`.
pub fn is_64_bit_process() -> bool {
    cfg!(target_pointer_width = "64")
}

/// `ProcessTools.GetChildProcesses` — direct children of `pid`.
pub fn get_child_processes(pid: u32) -> Vec<u32> {
    #[cfg(windows)]
    {
        use std::io;
        use windows::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
        use windows::Win32::System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
            TH32CS_SNAPPROCESS,
        };
        // SAFETY: snapshot handle is closed before returning; PROCESSENTRY32W
        // dwSize is set and szExeFile is NUL-terminated by the API.
        unsafe {
            let Ok(handle) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
                return Vec::new();
            };
            if handle == INVALID_HANDLE_VALUE {
                return Vec::new();
            }
            let mut children = Vec::new();
            let mut pe = PROCESSENTRY32W {
                dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            if Process32FirstW(handle, &mut pe).is_ok() {
                loop {
                    if pe.th32ParentProcessID == pid && pe.th32ProcessID != pid {
                        children.push(pe.th32ProcessID);
                    }
                    if Process32NextW(handle, &mut pe).is_err() {
                        break;
                    }
                }
            }
            let _ = CloseHandle(handle);
            let _ = io::Error::last_os_error();
            children
        }
    }
    #[cfg(not(windows))]
    {
        let _ = pid;
        Vec::new()
    }
}

fn kill_single(pid: u32) -> Result<(), std::io::Error> {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Threading::{OpenProcess, TerminateProcess, PROCESS_TERMINATE};
        // SAFETY: handle checked and closed on both paths.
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
            "kill requires Windows",
        ))
    }
}

/// `ProcessTools.KillChildProcesses`: kill every descendant of `pid`
/// (children first, recursively deepest-first like the C#).
pub fn kill_child_processes(pid: u32) {
    for id in get_child_processes(pid) {
        kill_process_and_child_processes(id);
    }
}

/// `ProcessTools.KillProcessAndChildProcesses`.
pub fn kill_process_and_child_processes(pid: u32) {
    kill_child_processes(pid);
    let _ = kill_single(pid);
}

/// Enumerate PIDs of processes whose image name matches `process_name`
/// (case-insensitive, without `.exe`, like `Process.GetProcessesByName`).
pub fn get_processes_by_name(process_name: &str) -> Vec<u32> {
    let target = process_name.to_lowercase();
    let mut out = Vec::new();
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
        use windows::Win32::System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
            TH32CS_SNAPPROCESS,
        };
        // SAFETY: handle closed before return, entry struct size set.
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
                    let stem = exe.strip_suffix(".exe").unwrap_or(&exe);
                    if stem.to_lowercase() == target {
                        out.push(pe.th32ProcessID);
                    }
                    if Process32NextW(handle, &mut pe).is_err() {
                        break;
                    }
                }
            }
            let _ = CloseHandle(handle);
        }
    }
    out
}

/// `ProcessTools.SafeKillProcess`: kill the first matching process and wait
/// for it to exit. Empty name is an error like `ArgumentException`.
pub fn safe_kill_process(process_name: &str) -> Result<bool, SeparateArgsError> {
    if process_name.is_empty() {
        return Err(SeparateArgsError::Empty(
            "Process name can't be null or empty".to_string(),
        ));
    }
    for pid in get_processes_by_name(process_name) {
        if kill_single(pid).is_err() {
            return Ok(false);
        }
        // Wait until the process is actually gone (polling the snapshot).
        for _ in 0..200 {
            if !get_processes_by_name(process_name).contains(&pid) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        return Ok(true);
    }
    Ok(true)
}

/// `ProcessTools.ShowMainWindow(string)`: bring every process named
/// `process_name` to the foreground.
pub fn show_main_window(process_name: &str) {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::{
            EnumWindows, GetWindowThreadProcessId, IsWindowVisible, SetForegroundWindow,
            ShowWindow, SW_SHOWNORMAL,
        };
        let pids = get_processes_by_name(process_name);
        if pids.is_empty() {
            return;
        }
        struct Ctx {
            pids: Vec<u32>,
        }
        unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: windows::Win32::Foundation::LPARAM) -> windows::core::BOOL {
            // SAFETY: lparam is the &mut Ctx passed below for the duration of the call.
            let ctx = unsafe { &mut *(lparam.0 as *mut Ctx) };
            let mut pid: u32 = 0;
            unsafe {
                GetWindowThreadProcessId(hwnd, Some(&mut pid));
            }
            if ctx.pids.contains(&pid) && unsafe { IsWindowVisible(hwnd).as_bool() } {
                unsafe {
                    let _ = ShowWindow(hwnd, SW_SHOWNORMAL);
                    let _ = SetForegroundWindow(hwnd);
                }
            }
            windows::core::BOOL(1)
        }
        let mut ctx = Ctx { pids };
        // SAFETY: callback lives for the call; lparam points to ctx on the stack.
        unsafe {
            let _ = EnumWindows(Some(enum_proc), windows::Win32::Foundation::LPARAM(&mut ctx as *mut Ctx as isize));
        }
    }
    #[cfg(not(windows))]
    {
        let _ = process_name;
    }
}

/// `ProcessTools.ShowMainWindow()` — current process name.
pub fn show_main_window_current() {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(stem) = exe.file_stem().and_then(|s| s.to_str()) {
            show_main_window(stem);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(f: &str, a: &str) -> ProcessStartCommand {
        ProcessStartCommand::with_args(f, a)
    }

    #[test]
    fn empty_rejected() {
        assert_eq!(
            separate_args_from_command("   "),
            Err(SeparateArgsError::Empty(ERROR_SEPARATE_ARGS_EMPTY.to_string()))
        );
    }

    #[test]
    fn quoted_with_args() {
        let c = separate_args_from_command("\"C:\\Program Files\\App\\app.exe\" /S /Q").unwrap();
        assert_eq!(c.file_name, "C:\\Program Files\\App\\app.exe");
        assert_eq!(c.arguments, "/S /Q");
    }

    #[test]
    fn unquoted_with_space_args() {
        let c = separate_args_from_command("C:\\App\\app.exe /S /Q").unwrap();
        assert_eq!(c.file_name, "C:\\App\\app.exe");
        assert_eq!(c.arguments, "/S /Q");
    }

    #[test]
    fn naked_exe() {
        let c = separate_args_from_command("app.exe").unwrap();
        assert_eq!(c.file_name, "app.exe");
        assert_eq!(c.arguments, "");
    }

    #[test]
    fn naked_path_no_ext() {
        let c = separate_args_from_command("C:\\Tools\\app").unwrap();
        assert_eq!(c.file_name, "C:\\Tools\\app");
        assert_eq!(c.arguments, "");
    }

    #[test]
    fn exe_then_path_argument() {
        // Format: ExecutableName C:\Argname.exe
        let c = separate_args_from_command("rundll32 C:\\Windows\\setup.exe,Entry").unwrap();
        assert_eq!(c.file_name, "rundll32");
        assert_eq!(c.arguments, "C:\\Windows\\setup.exe,Entry");
    }

    #[test]
    fn missing_quote_errors() {
        let e = separate_args_from_command("\"C:\\App\\app.exe /S").unwrap_err();
        assert_eq!(
            e,
            SeparateArgsError::Format(ERROR_SEPARATE_ARGS_MISSING_QUOTATION.to_string())
        );
    }

    #[test]
    fn no_dot_garbage_errors() {
        let e = separate_args_from_command("C:\\Tools\\app,x").unwrap_err();
        assert!(matches!(e, SeparateArgsError::Format(_)));
    }

    #[test]
    fn unquoted_args_with_spaces_split_at_space() {
        let c = separate_args_from_command("C:\\My Dir\\app.exe /arg one").unwrap();
        assert_eq!(c.file_name, "C:\\My Dir\\app.exe");
        assert_eq!(c.arguments, "/arg one");
    }

    #[test]
    fn quoted_args_after_exe() {
        let c = separate_args_from_command("C:\\App\\app.exe \"/arg with space\"").unwrap();
        assert_eq!(c.file_name, "C:\\App\\app.exe");
        assert_eq!(c.arguments, "\"/arg with space\"");
    }

    #[test]
    fn child_processes_of_self_sane() {
        let pid = std::process::id();
        assert!(!get_child_processes(pid).contains(&pid));
        assert!(get_child_processes(u32::MAX).is_empty());
        let _ = p("a.exe", "x");
    }

    #[test]
    fn kill_nonexistent_is_ok() {
        kill_process_and_child_processes(u32::MAX);
    }
}
