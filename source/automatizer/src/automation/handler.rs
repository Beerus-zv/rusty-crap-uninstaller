//! Port of `Automation/UninstallHandler.cs`.

use std::collections::HashMap;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use helper_tools::ResultWin32;
use kloc_tools::tools::process_tools;
use windows::Win32::Foundation::{
    CloseHandle, ERROR_BROKEN_PIPE, ERROR_PIPE_CONNECTED, HANDLE, INVALID_HANDLE_VALUE,
};
use windows::Win32::Storage::FileSystem::{PIPE_ACCESS_INBOUND, ReadFile};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, NAMED_PIPE_MODE, PIPE_READMODE_BYTE, PIPE_TYPE_BYTE,
    PIPE_WAIT,
};
use windows::Win32::System::Threading::{
    GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_ABOVE_NORMAL,
};
use windows::core::PCWSTR;

use crate::automation::manager;
use crate::localization::{self, Strings};
use crate::process::{self, Process};

const DAEMON_PIPE_NAME: &str = r"\\.\pipe\UninstallAutomatizerDaemon";
const PIPE_BUFFER_SIZE: u32 = 4096;
const PIPE_MAX_INSTANCES: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UninstallHandlerUpdateKind {
    Normal,
    Failed,
    Succeeded,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UninstallHandlerUpdateArgs {
    pub message: String,
    pub update_kind: UninstallHandlerUpdateKind,
}

impl UninstallHandlerUpdateArgs {
    fn new(update_kind: UninstallHandlerUpdateKind, message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            update_kind,
        }
    }
}

/// C# `UninstallerType` parsed through `Enum.TryParse` semantics.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParsedUninstallerType(pub i32);

impl ParsedUninstallerType {
    pub fn is_nsis(self) -> bool {
        self.0 == 4
    }

    /// `uType.ToString()`: defined member name, otherwise the raw number.
    pub fn display_name(self) -> String {
        defined_uninstaller_type_name(self.0)
            .map(str::to_string)
            .unwrap_or_else(|| self.0.to_string())
    }
}

fn defined_uninstaller_type_name(value: i32) -> Option<&'static str> {
    use app_model::uninstaller_type::UninstallerType;
    let t = match value {
        0 => UninstallerType::Unknown,
        1 => UninstallerType::Msiexec,
        2 => UninstallerType::InnoSetup,
        3 => UninstallerType::Steam,
        4 => UninstallerType::Nsis,
        5 => UninstallerType::InstallShield,
        6 => UninstallerType::SdbInst,
        7 => UninstallerType::WindowsFeature,
        8 => UninstallerType::WindowsUpdate,
        9 => UninstallerType::StoreApp,
        10 => UninstallerType::SimpleDelete,
        11 => UninstallerType::Chocolatey,
        12 => UninstallerType::Oculus,
        13 => UninstallerType::PowerShell,
        _ => return None,
    };
    Some(t.as_str())
}

fn parse_int_part(part: &str) -> Option<i32> {
    part.parse::<i32>().ok()
}

/// `Enum.TryParse<UninstallerType>(value, out result)` with the default
/// case-sensitive, whitespace-trimming, numeric-and-comma-flags semantics.
pub fn try_parse_uninstaller_type(value: &str) -> Option<ParsedUninstallerType> {
    use app_model::uninstaller_type::UninstallerType;

    let trimmed = value.trim();
    if trimmed.is_empty() {
        return None;
    }
    let first = trimmed.chars().next()?;
    if first.is_ascii_digit() || first == '+' || first == '-' {
        return parse_int_part(trimmed).map(ParsedUninstallerType);
    }

    let mut acc: i32 = 0;
    for part in trimmed.split(',') {
        let p = part.trim();
        if p.is_empty() {
            return None;
        }
        if let Some(t) = UninstallerType::parse(p) {
            acc |= t as i32;
        } else if let Some(n) = parse_int_part(p) {
            acc |= n;
        } else {
            return None;
        }
    }
    Some(ParsedUninstallerType(acc))
}

struct Shared {
    listener: Mutex<Option<Box<dyn Fn(&UninstallHandlerUpdateArgs) + Send + Sync>>>,
    previous_args: Mutex<Option<UninstallHandlerUpdateArgs>>,
    abort: AtomicBool,
    return_value: Arc<AtomicI32>,
    running_hooks: Mutex<HashMap<i32, JoinHandle<()>>>,
}

pub struct UninstallHandler {
    kill_on_fail: bool,
    uninstall_target: String,
    is_daemon: bool,
    shared: Arc<Shared>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl Default for UninstallHandler {
    fn default() -> Self {
        Self::new()
    }
}

impl UninstallHandler {
    pub fn new() -> Self {
        Self {
            kill_on_fail: false,
            uninstall_target: String::new(),
            is_daemon: false,
            shared: Arc::new(Shared {
                listener: Mutex::new(None),
                previous_args: Mutex::new(None),
                abort: AtomicBool::new(false),
                return_value: Arc::new(AtomicI32::new(ResultWin32::ERROR_SUCCESS.0)),
                running_hooks: Mutex::new(HashMap::new()),
            }),
            thread: Mutex::new(None),
        }
    }

    #[allow(dead_code)] // parity accessor, exercised by unit tests
    pub fn kill_on_fail(&self) -> bool {
        self.kill_on_fail
    }

    #[allow(dead_code)] // parity accessor, exercised by unit tests
    pub fn uninstall_target(&self) -> &str {
        &self.uninstall_target
    }

    pub fn is_daemon(&self) -> bool {
        self.is_daemon
    }

    pub fn set_status_listener(
        &self,
        listener: Option<Box<dyn Fn(&UninstallHandlerUpdateArgs) + Send + Sync>>,
    ) {
        *self.shared.listener.lock().unwrap() = listener;
    }

    #[allow(dead_code)] // parity accessor, used by the front door via the shared counter
    pub fn return_value(&self) -> i32 {
        self.shared.return_value.load(Ordering::SeqCst)
    }

    /// Shared handle to the process exit code so the front door can read it
    /// after the window loop has consumed the app.
    pub fn return_value_counter(&self) -> Arc<AtomicI32> {
        Arc::clone(&self.shared.return_value)
    }

    fn set_return_value(&self, value: i32) {
        self.shared.return_value.store(value, Ordering::SeqCst);
    }

    pub fn abort(&self) {
        self.shared.abort.store(true, Ordering::SeqCst);
    }

    #[allow(dead_code)] // explicit NotImplementedException parity
    pub fn pause(&self) {
        panic!("The method or operation is not implemented.");
    }

    #[allow(dead_code)] // explicit NotImplementedException parity
    pub fn resume(&self) {
        panic!("The method or operation is not implemented.");
    }

    fn emit(shared: &Arc<Shared>, e: UninstallHandlerUpdateArgs) {
        {
            let mut previous = shared.previous_args.lock().unwrap();
            if previous.as_ref() == Some(&e) {
                return;
            }
            *previous = Some(e.clone());
        }
        if let Some(listener) = shared.listener.lock().unwrap().as_ref() {
            listener(&e);
        }
        log_console_line(&e.message);
    }

    fn on_status_update(&self, e: UninstallHandlerUpdateArgs) {
        Self::emit(&self.shared, e);
    }

    fn strings() -> &'static Strings {
        localization::current_strings()
    }

    /// `UninstallHandler.Start`.
    pub fn start(&mut self, args: &[String]) {
        if args.len() == 1 && args[0].eq_ignore_ascii_case("/d") {
            self.start_daemon();
            return;
        }

        self.is_daemon = false;

        if args.len() < 2 {
            self.set_return_value(ResultWin32::ERROR_BAD_ARGUMENTS.0);
            self.on_status_update(UninstallHandlerUpdateArgs::new(
                UninstallHandlerUpdateKind::Failed,
                Self::strings().error_invalid_number_of_arguments,
            ));
            return;
        }

        let Some(u_type) = try_parse_uninstaller_type(&args[0]) else {
            self.set_return_value(ResultWin32::ERROR_BAD_ARGUMENTS.0);
            self.on_status_update(UninstallHandlerUpdateArgs::new(
                UninstallHandlerUpdateKind::Failed,
                localization::format_template(
                    Self::strings().error_unknown_uninstaller_type,
                    &[args[0].clone()],
                ),
            ));
            return;
        };

        let mut rest: &[String] = &args[1..];
        if rest[0].eq_ignore_ascii_case("/k") {
            rest = &rest[1..];
            self.kill_on_fail = true;
        }

        self.uninstall_target = rest.join(" ");

        let file_name = process_tools::separate_args_from_command(&self.uninstall_target)
            .map(|c| c.file_name)
            .unwrap_or_default();
        if !Path::new(&file_name).exists() {
            self.set_return_value(ResultWin32::ERROR_BAD_ARGUMENTS.0);
            self.on_status_update(UninstallHandlerUpdateArgs::new(
                UninstallHandlerUpdateKind::Failed,
                localization::format_template(
                    Self::strings().error_invalid_path,
                    std::slice::from_ref(&self.uninstall_target),
                ),
            ));
            return;
        }

        if !u_type.is_nsis() {
            self.set_return_value(ResultWin32::ERROR_BAD_ARGUMENTS.0);
            self.on_status_update(UninstallHandlerUpdateArgs::new(
                UninstallHandlerUpdateKind::Failed,
                localization::format_template(
                    Self::strings().error_not_supported,
                    &[u_type.display_name()],
                ),
            ));
            return;
        }

        self.on_status_update(UninstallHandlerUpdateArgs::new(
            UninstallHandlerUpdateKind::Normal,
            localization::format_template(
                Self::strings().message_starting,
                std::slice::from_ref(&self.uninstall_target),
            ),
        ));

        let shared = Arc::clone(&self.shared);
        let target = self.uninstall_target.clone();
        let kill_on_fail = self.kill_on_fail;
        let handle = std::thread::Builder::new()
            .name("AutomationThread".to_string())
            .spawn(move || {
                raise_thread_priority();
                automation_thread(shared, target, kill_on_fail);
            })
            .expect("spawn AutomationThread");
        *self.thread.lock().unwrap() = Some(handle);
    }

    fn start_daemon(&mut self) {
        self.is_daemon = true;
        self.on_status_update(UninstallHandlerUpdateArgs::new(
            UninstallHandlerUpdateKind::Normal,
            Self::strings().uninstall_handler_start_daemon,
        ));

        let shared = Arc::clone(&self.shared);
        let handle = std::thread::Builder::new()
            .name("AutomationThread".to_string())
            .spawn(move || {
                raise_thread_priority();
                daemon_thread(shared);
            })
            .expect("spawn AutomationThread");
        *self.thread.lock().unwrap() = Some(handle);
    }

    /// Joins the automation/daemon thread. C# foreground threads keep the
    /// process alive after `Application.Run` returns, so the Rust front door
    /// waits here before exiting.
    pub fn join(&self) {
        let handle = self.thread.lock().unwrap().take();
        if let Some(handle) = handle {
            let _ = handle.join();
        }
    }
}

/// C# redirects `Console.Out`/`Console.Error` to the log writer in
/// `LogWriter.StartLogging`, so console output lands in the `.log` file only.
pub(crate) fn log_console_line(message: &str) {
    let _ = helper_tools::log_writer::write_message_to_log(message);
}

fn raise_thread_priority() {
    // SAFETY: GetCurrentThread returns a pseudo-handle valid for the calling thread.
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL);
    }
}

fn automatize_status_callback(shared: &Arc<Shared>, s: &str) -> Result<(), String> {
    if shared.abort.load(Ordering::SeqCst) {
        return Err(UninstallHandler::strings().message_user_cancelled.to_string());
    }
    UninstallHandler::emit(
        shared,
        UninstallHandlerUpdateArgs::new(UninstallHandlerUpdateKind::Normal, s),
    );
    Ok(())
}

fn automation_thread(shared: Arc<Shared>, target: String, kill_on_fail: bool) {
    let result = manager::uninstall_nsis_quietly(&target, &|s| {
        automatize_status_callback(&shared, s)
    });

    match result {
        Ok(()) => {
            UninstallHandler::emit(
                &shared,
                UninstallHandlerUpdateArgs::new(
                    UninstallHandlerUpdateKind::Succeeded,
                    UninstallHandler::strings().message_success,
                ),
            );
        }
        Err(ex) => {
            let inner = ex
                .inner_message
                .clone()
                .unwrap_or_else(|| ex.message.clone());
            UninstallHandler::emit(
                &shared,
                UninstallHandlerUpdateArgs::new(
                    UninstallHandlerUpdateKind::Failed,
                    localization::format_template(
                        UninstallHandler::strings().message_uninstall_failed,
                        &[inner],
                    ),
                ),
            );

            if kill_on_fail {
                if let Some(pid) = ex.uninstaller_pid {
                    // ex.UninstallerProcess.Kill(entireProcessTree: true),
                    // process errors ignored.
                    if let Ok(process) = Process::from_pid(pid) {
                        process.kill_tree();
                    }
                }
            }

            shared
                .return_value
                .store(ResultWin32::ERROR_FUNCTION_FAILED.0, Ordering::SeqCst);
        }
    }
}

struct OwnedPipeHandle(HANDLE);

impl Drop for OwnedPipeHandle {
    fn drop(&mut self) {
        if !self.0.is_invalid() && self.0 != INVALID_HANDLE_VALUE {
            // SAFETY: handle owned exclusively by this guard.
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

/// `DaemonThread`.
fn daemon_thread(shared: Arc<Shared>) {
    match daemon_loop(&shared) {
        Ok(()) => {}
        Err(message) => {
            UninstallHandler::emit(
                &shared,
                UninstallHandlerUpdateArgs::new(
                    UninstallHandlerUpdateKind::Normal,
                    format!(
                        "{}{}",
                        UninstallHandler::strings().uninstall_handler_daemon_stopped_reason,
                        message
                    ),
                ),
            );
        }
    }
    UninstallHandler::emit(
        &shared,
        UninstallHandlerUpdateArgs::new(
            UninstallHandlerUpdateKind::Succeeded,
            UninstallHandler::strings().message_success,
        ),
    );
}

fn daemon_loop(shared: &Arc<Shared>) -> Result<(), String> {
    let pipe_name = wide(DAEMON_PIPE_NAME);
    // SAFETY: NUL-terminated name outlives the call; default security.
    let raw_handle = unsafe {
        CreateNamedPipeW(
            PCWSTR(pipe_name.as_ptr()),
            PIPE_ACCESS_INBOUND,
            NAMED_PIPE_MODE(PIPE_TYPE_BYTE.0 | PIPE_READMODE_BYTE.0 | PIPE_WAIT.0),
            PIPE_MAX_INSTANCES,
            PIPE_BUFFER_SIZE,
            PIPE_BUFFER_SIZE,
            0,
            None,
        )
    };
    if raw_handle == INVALID_HANDLE_VALUE || raw_handle.is_invalid() {
        return Err(std::io::Error::last_os_error().to_string());
    }
    let server = OwnedPipeHandle(raw_handle);

    loop {
        // SAFETY: handle is a valid named pipe server handle.
        match unsafe { ConnectNamedPipe(server.0, None) } {
            Ok(()) => {}
            Err(e) if e.code() == ERROR_PIPE_CONNECTED.to_hresult() => {}
            Err(e) => return Err(e.to_string()),
        }

        let mut pending: Vec<u8> = Vec::new();
        loop {
            let mut buffer = [0u8; PIPE_BUFFER_SIZE as usize];
            let mut read: u32 = 0;
            // SAFETY: buffer is valid for len bytes; read out pointer valid.
            let read_result = unsafe {
                ReadFile(server.0, Some(&mut buffer), Some(&mut read), None)
            };
            match read_result {
                Ok(()) => {
                    pending.extend_from_slice(&buffer[..read as usize]);
                }
                Err(e) if e.code() == ERROR_BROKEN_PIPE.to_hresult() => {
                    // EOF: .NET ReadLine returns any trailing buffered text
                    // first, then null forever.
                    if !pending.is_empty() {
                        let line = take_line(&mut pending);
                        if process_daemon_line(shared, &line)? {
                            return Ok(());
                        }
                    }
                    handle_daemon_eof(shared, &mut pending, true)?;
                    continue;
                }
                Err(e) => return Err(e.to_string()),
            }

            while let Some(pos) = pending.iter().position(|&b| b == b'\n') {
                let mut line_bytes: Vec<u8> = pending.drain(..=pos).collect();
                line_bytes.pop();
                if line_bytes.last() == Some(&b'\r') {
                    line_bytes.pop();
                }
                let line = String::from_utf8_lossy(&line_bytes).into_owned();
                if process_daemon_line(shared, &line)? {
                    return Ok(());
                }
            }
        }
    }
}

fn take_line(pending: &mut Vec<u8>) -> String {
    let mut bytes = std::mem::take(pending);
    if bytes.last() == Some(&b'\r') {
        bytes.pop();
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

fn handle_daemon_eof(
    _shared: &Arc<Shared>,
    _pending: &mut Vec<u8>,
    _eof: bool,
) -> Result<(), String> {
    // C#: `if (line == null) { Thread.Sleep(500); continue; }` on the same
    // reader; once the pipe is broken ReadLine keeps returning null.
    loop {
        std::thread::sleep(Duration::from_millis(500));
    }
}

/// Returns Ok(true) when the daemon should stop.
fn process_daemon_line(shared: &Arc<Shared>, line: &str) -> Result<bool, String> {
    let line = line.to_lowercase();
    if line == "stop" {
        return Ok(true);
    }

    let pid = match line.trim().parse::<i32>() {
        Ok(pid) => pid,
        Err(_) => {
            UninstallHandler::emit(
                shared,
                UninstallHandlerUpdateArgs::new(
                    UninstallHandlerUpdateKind::Normal,
                    localization::format_template(
                        UninstallHandler::strings().uninstall_handler_invalid_process_number,
                        &["0".to_string()],
                    ),
                ),
            );
            return Ok(false);
        }
    };

    // Per-line `catch (SystemException ex) { Console.WriteLine(ex); }`.
    let result = (|| -> Result<(), String> {
        {
            let hooks = shared.running_hooks.lock().unwrap();
            if let Some(handle) = hooks.get(&pid) {
                if !handle.is_finished() {
                    return Ok(());
                }
            }
        }

        if pid <= 0 {
            return Err(format!(
                "Process with an Id of {pid} is not running."
            ));
        }
        let pid_u = pid as u32;
        let target = Process::from_pid(pid_u)?;
        let target_name = process::process_name_by_pid(target.pid()).unwrap_or_default();
        let current_name = process::current_process_name();
        if !process_can_be_automatized(pid, &target_name, &current_name) {
            return Ok(());
        }

        let shared_clone = Arc::clone(shared);
        let handle = std::thread::Builder::new()
            .name("AutomatizerTask".to_string())
            .spawn(move || {
                let res = manager::automatize_application(pid_u, &|s| {
                    automatize_status_callback(&shared_clone, s)
                });
                if let Err(ex) = res {
                    let inner = ex
                        .inner_message
                        .clone()
                        .unwrap_or_else(|| ex.message.clone());
                    UninstallHandler::emit(
                        &shared_clone,
                        UninstallHandlerUpdateArgs::new(
                            UninstallHandlerUpdateKind::Normal,
                            localization::format_template(
                                UninstallHandler::strings().message_uninstall_failed,
                                &[inner],
                            ),
                        ),
                    );
                }
                shared_clone.running_hooks.lock().unwrap().remove(&pid);
            })
            .map_err(|e| e.to_string())?;
        shared
            .running_hooks
            .lock()
            .unwrap()
            .insert(pid, handle);
        Ok(())
    })();

    if let Err(e) = result {
        log_console_line(&e);
    }
    Ok(false)
}

fn process_can_be_automatized(pid: i32, target_process_name: &str, current_process_name: &str) -> bool {
    pid > 4 && target_process_name != current_process_name
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Strings for the active UI culture, same lookup the handler uses.
    fn cur() -> &'static crate::localization::Strings {
        crate::localization::current_strings()
    }

    #[test]
    fn neutral_resources_are_english() {
        let s = crate::localization::strings_for_culture("");
        assert_eq!(s.error_invalid_number_of_arguments, "Invalid number of arguments.");
        assert_eq!(s.message_automation_failed, "Automatic uninstallation failed.");
        assert_eq!(s.message_success, "Automation was successful!");
    }

    #[test]
    fn try_parse_names_and_numbers() {
        assert_eq!(try_parse_uninstaller_type("Nsis"), Some(ParsedUninstallerType(4)));
        assert_eq!(try_parse_uninstaller_type("  Nsis  "), Some(ParsedUninstallerType(4)));
        assert_eq!(try_parse_uninstaller_type("Unknown"), Some(ParsedUninstallerType(0)));
        assert_eq!(try_parse_uninstaller_type("nsis"), None);
        assert_eq!(try_parse_uninstaller_type("4"), Some(ParsedUninstallerType(4)));
        assert_eq!(try_parse_uninstaller_type("+4"), Some(ParsedUninstallerType(4)));
        assert_eq!(try_parse_uninstaller_type("-4"), Some(ParsedUninstallerType(-4)));
        assert_eq!(try_parse_uninstaller_type("99"), Some(ParsedUninstallerType(99)));
    }

    #[test]
    fn try_parse_rejects_and_flags() {
        assert_eq!(try_parse_uninstaller_type("NSIS"), None);
        assert_eq!(try_parse_uninstaller_type("4.0"), None);
        assert_eq!(try_parse_uninstaller_type(""), None);
        assert_eq!(try_parse_uninstaller_type("Nsis,"), None);
        assert_eq!(try_parse_uninstaller_type("Nsis, Steam"), Some(ParsedUninstallerType(7)));
        assert_eq!(try_parse_uninstaller_type("Nsis,Unknown"), Some(ParsedUninstallerType(4)));
    }

    #[test]
    fn display_names_and_undefined_raw() {
        assert_eq!(ParsedUninstallerType(4).display_name(), "Nsis");
        assert_eq!(ParsedUninstallerType(0).display_name(), "Unknown");
        assert_eq!(ParsedUninstallerType(99).display_name(), "99");
        assert_eq!(ParsedUninstallerType(-1).display_name(), "-1");
        assert!(ParsedUninstallerType(4).is_nsis());
        assert!(!ParsedUninstallerType(3).is_nsis());
    }

    #[test]
    fn missing_args_fail_with_160() {
        let mut h = UninstallHandler::new();
        let events = Arc::new(Mutex::new(Vec::<UninstallHandlerUpdateArgs>::new()));
        let events_clone = Arc::clone(&events);
        h.set_status_listener(Some(Box::new(move |e| {
            events_clone.lock().unwrap().push(e.clone());
        })));
        h.start(&[]);
        assert_eq!(h.return_value(), 160);
        let got = events.lock().unwrap().clone();
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].update_kind, UninstallHandlerUpdateKind::Failed);
        assert_eq!(got[0].message, cur().error_invalid_number_of_arguments);
    }

    #[test]
    fn unknown_type_fails_with_160() {
        let mut h = UninstallHandler::new();
        let events = Arc::new(Mutex::new(Vec::<String>::new()));
        let events_clone = Arc::clone(&events);
        h.set_status_listener(Some(Box::new(move |e| {
            events_clone.lock().unwrap().push(e.message.clone());
        })));
        h.start(&["bogus".to_string(), "C:\\nothing.exe".to_string()]);
        assert_eq!(h.return_value(), 160);
        assert_eq!(
            events.lock().unwrap().as_slice(),
            [localization::format_template(
                cur().error_unknown_uninstaller_type,
                &["bogus".to_string()]
            )]
        );
    }

    #[test]
    fn invalid_path_fails_with_160() {
        let mut h = UninstallHandler::new();
        let events = Arc::new(Mutex::new(Vec::<String>::new()));
        let events_clone = Arc::clone(&events);
        h.set_status_listener(Some(Box::new(move |e| {
            events_clone.lock().unwrap().push(e.message.clone());
        })));
        h.start(&[
            "Nsis".to_string(),
            r"C:\definitely-missing\uninstall.exe".to_string(),
        ]);
        assert_eq!(h.return_value(), 160);
        assert_eq!(
            events.lock().unwrap().as_slice(),
            [localization::format_template(
                cur().error_invalid_path,
                &[r"C:\definitely-missing\uninstall.exe".to_string()]
            )]
        );
    }

    #[test]
    fn non_nsis_existing_file_fails_not_supported() {
        let exe = std::env::current_exe().unwrap();
        let mut h = UninstallHandler::new();
        let events = Arc::new(Mutex::new(Vec::<String>::new()));
        let events_clone = Arc::clone(&events);
        h.set_status_listener(Some(Box::new(move |e| {
            events_clone.lock().unwrap().push(e.message.clone());
        })));
        h.start(&["Steam".to_string(), format!("\"{}\"", exe.display())]);
        assert_eq!(h.return_value(), 160);
        assert_eq!(
            events.lock().unwrap().as_slice(),
            [localization::format_template(
                cur().error_not_supported,
                &["Steam".to_string()]
            )]
        );
    }

    #[test]
    fn kill_flag_is_parsed() {
        let exe = std::env::current_exe().unwrap();
        let mut h = UninstallHandler::new();
        h.start(&["Steam".to_string(), "/k".to_string(), format!("\"{}\"", exe.display())]);
        assert!(h.kill_on_fail());
        assert_eq!(h.uninstall_target(), format!("\"{}\"", exe.display()));
    }

    #[test]
    fn dedupe_updates_and_abort() {
        let h = UninstallHandler::new();
        let events = Arc::new(Mutex::new(Vec::<UninstallHandlerUpdateArgs>::new()));
        let events_clone = Arc::clone(&events);
        h.set_status_listener(Some(Box::new(move |e| {
            events_clone.lock().unwrap().push(e.clone());
        })));
        let a = UninstallHandlerUpdateArgs::new(UninstallHandlerUpdateKind::Normal, "x");
        h.on_status_update(a.clone());
        h.on_status_update(a);
        h.on_status_update(UninstallHandlerUpdateArgs::new(
            UninstallHandlerUpdateKind::Normal,
            "y",
        ));
        assert_eq!(events.lock().unwrap().len(), 2);
        h.abort();
        assert!(h.shared.abort.load(Ordering::SeqCst));
    }

    #[test]
    fn pause_panics_like_not_implemented() {
        let h = UninstallHandler::new();
        assert!(std::panic::catch_unwind(|| h.pause()).is_err());
        assert!(std::panic::catch_unwind(|| h.resume()).is_err());
    }
}
