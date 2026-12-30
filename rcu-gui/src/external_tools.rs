//! Port of `AppUninstaller.RunExternalCommands` and the `StartAndWait`
//! helper used for pre/post-uninstall external commands.
//!
//! Each non-empty line of the setting is one command: an executable path
//! (quoted if it contains spaces) followed by raw argument text. Failures are
//! collected as formatted message bodies for the "External execute failed"
//! dialog; the remaining commands still run.

use std::path::{Path, PathBuf};
use std::process::Command;

use kloc_tools::tools::process_tools;

fn absolute_path(path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        match std::env::current_dir() {
            Ok(dir) => dir.join(path),
            Err(_) => path.to_path_buf(),
        }
    }
}

fn run_one(line: &str) -> Result<(), String> {
    let parsed = process_tools::separate_args_from_command(line).map_err(|e| e.to_string())?;
    let full = absolute_path(Path::new(&parsed.file_name));
    if !full.is_file() {
        return Err(crate::i18n::tr("File not found."));
    }

    let mut cmd = Command::new(&full);
    if !parsed.arguments.is_empty() {
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.raw_arg(&parsed.arguments);
        }
        #[cfg(not(windows))]
        {
            cmd.arg(&parsed.arguments);
        }
    }
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    let pid = child.id();
    child.wait().map_err(|e| e.to_string())?;

    // `ProcessExtensions.StartAndWait` keeps waiting while the started
    // process still has children, so launcher-style tools finish first.
    loop {
        let children = process_tools::get_child_processes(pid);
        let Some(&child_pid) = children.first() else {
            break;
        };
        wait_for_process(child_pid, 1000);
    }
    Ok(())
}

#[cfg(windows)]
fn wait_for_process(pid: u32, timeout_ms: u32) {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) else {
            return;
        };
        let _ = WaitForSingleObject(handle, timeout_ms);
        let _ = CloseHandle(handle);
    }
}

#[cfg(not(windows))]
fn wait_for_process(_pid: u32, _timeout_ms: u32) {}

/// Runs each command line synchronously and returns one formatted error body
/// per failed command.
pub fn run_external_commands(commands: &str) -> Vec<String> {
    let mut failures = Vec::new();
    let header_template = crate::i18n::tr("Following command failed to execute:\n{0}");
    let details_template = crate::i18n::tr("\n\nError details:\n");
    for line in commands.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if let Err(err) = run_one(line) {
            let header = header_template.replace("{0}", line);
            failures.push(format!("{header}{details_template}{err}"));
        }
    }
    failures
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_executable_reports_file_not_found() {
        let _guard = crate::i18n::LANGUAGE_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let failures = run_external_commands("C:\\definitely-not-here\\missing-tool.exe --flag");
        assert_eq!(failures.len(), 1);
        assert!(failures[0].contains("missing-tool.exe"));
        assert!(failures[0].contains(crate::i18n::tr("File not found.").as_str()));
    }

    #[test]
    fn empty_lines_are_skipped() {
        let failures = run_external_commands("\n  \n\r\n");
        assert!(failures.is_empty());
    }
}
