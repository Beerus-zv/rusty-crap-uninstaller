//! Port of `source/BCU-console/Program.cs` (BCU-console front end).

use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use app_model::config::UninstallToolsGlobalConfig;
use app_model::entry::ApplicationUninstallerEntry;
use app_model::junk::confidence::ConfidenceLevel;
use app_model::junk::containers::{
    FileSystemJunk, IJunkResult, RegistryKeyJunk, RegistryValueJunk, RunProcessJunk,
};
use app_model::lists::UninstallList;
use app_model::progress::{ListGenerationCallback, ListGenerationProgress};
use app_model::serializer;
use engine::factory::get_uninstaller_entries;
use engine::junk::{StartupJunkNode, find_junk};
use engine::uninstaller::{
    BulkUninstallConfiguration, BulkUninstallEntry, UninstallStatus, create_bulk_uninstall_task,
};
use kloc_tools::extensions::string_ext::{self, Comparison, NormalizationForm};

#[cfg(windows)]
use windows::Win32::System::Console::{
    CONSOLE_MODE, CONSOLE_SCREEN_BUFFER_INFO, COORD, INPUT_RECORD, KEY_EVENT,
    GetConsoleMode, GetConsoleProcessList, GetConsoleScreenBufferInfo, GetStdHandle,
    ReadConsoleInputW, STD_ERROR_HANDLE, STD_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
    SetConsoleCursorPosition, WriteConsoleW,
};

const HEADER: &str = "RCU-console, Version=6.3.0.0, Culture=neutral, PublicKeyToken=null";
const HELP: &str = include_str!("help.txt");

#[cfg(windows)]
static WRITE_LOCK: Mutex<()> = Mutex::new(());

#[derive(Clone, Copy)]
enum Encoding {
    Utf16Le,
    Utf8,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Sink {
    Stdout,
    Stderr,
}

#[derive(Clone, Copy)]
struct Console {
    encoding: Encoding,
    text_to_stderr: bool,
}

impl Console {
    fn new(machine_readable: bool) -> Self {
        if machine_readable {
            Self {
                encoding: Encoding::Utf8,
                text_to_stderr: true,
            }
        } else {
            Self {
                encoding: Encoding::Utf16Le,
                text_to_stderr: false,
            }
        }
    }

    fn text_sink(&self) -> Sink {
        if self.text_to_stderr {
            Sink::Stderr
        } else {
            Sink::Stdout
        }
    }

    fn text_line(&self, text: &str) {
        write_text(self.text_sink(), self.encoding, text, true);
    }

    fn text_write(&self, text: &str) {
        write_text(self.text_sink(), self.encoding, text, false);
    }

    fn text_line_units(&self, units: &[u16]) {
        write_units(self.text_sink(), self.encoding, units, true);
    }

    fn data_line(&self, text: &str) {
        write_text(Sink::Stdout, Encoding::Utf8, text, true);
    }
}

fn write_text(sink: Sink, encoding: Encoding, text: &str, newline: bool) {
    let mut units: Vec<u16> = text.encode_utf16().collect();
    if newline {
        units.push(0x000D);
        units.push(0x000A);
    }
    write_units(sink, encoding, &units, false);
}

fn write_units(sink: Sink, encoding: Encoding, units: &[u16], newline: bool) {
    #[cfg(windows)]
    let _guard = WRITE_LOCK.lock().unwrap_or_else(|e| e.into_inner());

    let mut owned;
    let mut all: &[u16] = units;
    if newline {
        owned = Vec::with_capacity(units.len() + 2);
        owned.extend_from_slice(units);
        owned.push(0x000D);
        owned.push(0x000A);
        all = &owned;
    }

    #[cfg(windows)]
    {
        if sink_is_console(sink) {
            unsafe {
                if let Ok(handle) = GetStdHandle(sink_std_handle(sink)) {
                    let _ = WriteConsoleW(handle, all, None, None);
                    return;
                }
            }
        }
    }

    match encoding {
        Encoding::Utf16Le => {
            let mut bytes = Vec::with_capacity(all.len() * 2);
            for unit in all {
                bytes.extend_from_slice(&unit.to_le_bytes());
            }
            write_raw(sink, &bytes);
        }
        Encoding::Utf8 => {
            let text = String::from_utf16_lossy(all);
            write_raw(sink, text.as_bytes());
        }
    }
}

fn write_raw(sink: Sink, bytes: &[u8]) {
    match sink {
        Sink::Stdout => {
            let mut out = std::io::stdout().lock();
            let _ = out.write_all(bytes);
            let _ = out.flush();
        }
        Sink::Stderr => {
            let mut out = std::io::stderr().lock();
            let _ = out.write_all(bytes);
            let _ = out.flush();
        }
    }
}

#[cfg(windows)]
fn sink_std_handle(sink: Sink) -> STD_HANDLE {
    match sink {
        Sink::Stdout => STD_OUTPUT_HANDLE,
        Sink::Stderr => STD_ERROR_HANDLE,
    }
}

#[cfg(windows)]
fn sink_is_console(sink: Sink) -> bool {
    unsafe {
        let Ok(handle) = GetStdHandle(sink_std_handle(sink)) else {
            return false;
        };
        let mut mode = CONSOLE_MODE(0);
        GetConsoleMode(handle, &mut mode).is_ok()
    }
}

#[cfg(windows)]
fn stdin_is_redirected() -> bool {
    unsafe {
        let Ok(handle) = GetStdHandle(STD_INPUT_HANDLE) else {
            return true;
        };
        let mut mode = CONSOLE_MODE(0);
        GetConsoleMode(handle, &mut mode).is_err()
    }
}

#[cfg(windows)]
fn stdout_is_redirected() -> bool {
    unsafe {
        let Ok(handle) = GetStdHandle(STD_OUTPUT_HANDLE) else {
            return true;
        };
        let mut mode = CONSOLE_MODE(0);
        GetConsoleMode(handle, &mut mode).is_err()
    }
}

#[cfg(windows)]
fn launched_standalone() -> bool {
    unsafe {
        let mut process_ids = [0u32; 2];
        let count = GetConsoleProcessList(&mut process_ids);
        count == 1
    }
}

#[cfg(windows)]
fn read_console_key() -> Result<u16, String> {
    if stdin_is_redirected() {
        return Err(
            "Cannot read keys when either application does not have a console or when console input has been redirected. Try Console.Read.".to_string(),
        );
    }
    unsafe {
        let handle = GetStdHandle(STD_INPUT_HANDLE).map_err(|e| e.to_string())?;
        loop {
            let mut record = INPUT_RECORD::default();
            let mut read: u32 = 0;
            ReadConsoleInputW(handle, std::slice::from_mut(&mut record), &mut read)
                .map_err(|e| e.to_string())?;
            if read == 0 {
                continue;
            }
            if u32::from(record.EventType) == KEY_EVENT {
                let key_event = record.Event.KeyEvent;
                if key_event.bKeyDown.as_bool() {
                    return Ok(key_event.wVirtualKeyCode);
                }
            }
        }
    }
}

pub fn run(args: &[String]) -> i32 {
    let machine_readable = get_format_argument(args).is_some();
    let out = Console::new(machine_readable);
    match run_inner(args, &out) {
        Ok(code) => code,
        Err(message) => {
            out.text_line("Encountered an unexpected error!");
            out.text_line(&message);
            13
        }
    }
}

fn run_inner(args: &[String], out: &Console) -> Result<i32, String> {
    out.text_line(HEADER);
    out.text_line("");

    if args.is_empty()
        || args.iter().any(|x| {
            x.eq_ignore_ascii_case("help") || x.eq_ignore_ascii_case("/?")
        })
    {
        show_help(out);
        wait_for_key_if_standalone(out);
        return Ok(0);
    }

    let command_raw = &args[0];
    let normalized = string_ext::safe_normalize(command_raw, NormalizationForm::FormC)
        .unwrap_or_else(|_| command_raw.clone());
    let command = normalized.to_lowercase();
    let rest = &args[1..];

    match command.as_str() {
        "uninstall" => process_uninstall_command(rest, out),
        "list" => process_list_command(rest, out),
        "export" => process_export_command(rest, out),
        _ => {
            out.text_line(&format!("Invalid command \"{}\"\n", command_raw));
            show_help(out);
            Ok(1)
        }
    }
}

fn show_help(out: &Console) {
    let text = HELP.replace('\n', "\r\n");
    out.text_line(&text);
}

fn wait_for_key_if_standalone(out: &Console) {
    if stdin_is_redirected() || !launched_standalone() {
        return;
    }
    out.text_line("");
    out.text_line("Press any key to exit...");
    let _ = read_console_key();
}

fn process_list_command(args: &[String], out: &Console) -> Result<i32, String> {
    let is_verbose = has_flag(args, "/V");
    let is_quiet = has_flag(args, "/Q");
    let is_unattended = has_flag(args, "/U");

    let format = get_format_argument(args);
    if let Some(format) = &format {
        if !is_supported_format(format) {
            return Ok(show_invalid_syntax_error(
                out,
                &format!(
                    "Unsupported format \"{}\", valid formats are \"json\" and \"xml\"",
                    format
                ),
            ));
        }
    }

    let apps = query_apps(is_quiet, is_unattended, is_verbose, out)?;

    if let Some(format) = &format {
        let text = if format.eq_ignore_ascii_case("json") {
            serializer::serialize_application_entries_to_json(&apps)
        } else {
            serializer::serialize_application_entries_to_xml(&apps)
        };
        out.data_line(&text);
        return Ok(0);
    }

    let mut header = Vec::new();
    header.extend(pad_units("Display Name", 40));
    header.extend([0x20, 0x20]);
    header.extend(pad_units("Version", 20));
    header.extend([0x20, 0x20]);
    header.extend(pad_units("Source", 40));
    out.text_line_units(&header);
    out.text_line(&"-".repeat(102));

    for entry in &apps {
        let name = truncate_units(&entry.display_name_trimmed(), 40);
        let version = truncate_units(entry.display_version.as_deref().unwrap_or(""), 20);
        let source = truncate_units(entry.about_url.as_deref().unwrap_or(""), 40);
        let mut line = Vec::new();
        line.extend(pad_units_owned(name, 40));
        line.extend([0x20, 0x20]);
        line.extend(pad_units_owned(version, 20));
        line.extend([0x20, 0x20]);
        line.extend(pad_units_owned(source, 40));
        out.text_line_units(&line);
    }
    Ok(0)
}

fn process_export_command(args: &[String], out: &Console) -> Result<i32, String> {
    let is_verbose = has_flag(args, "/V");
    let is_quiet = has_flag(args, "/Q");
    let is_unattended = has_flag(args, "/U");

    let format = get_format_argument(args);
    if let Some(format) = &format {
        if !is_supported_format(format) {
            return Ok(show_invalid_syntax_error(
                out,
                &format!(
                    "Unsupported format \"{}\", valid formats are \"json\" and \"xml\"",
                    format
                ),
            ));
        }
    }

    let remaining: Vec<&String> = args
        .iter()
        .filter(|x| !x.starts_with('/') && !x.starts_with("--"))
        .collect();
    if remaining.len() != 1 {
        return Ok(show_invalid_syntax_error(
            out,
            "Missing export filename or invalid arguments",
        ));
    }
    let filename = remaining[0].as_str();

    out.text_line(&format!("Starting export to {}", filename));
    let apps = query_apps(is_quiet, is_unattended, is_verbose, out)?;

    out.text_line("Exporting data...");
    if format
        .as_deref()
        .is_some_and(|f| f.eq_ignore_ascii_case("json"))
    {
        serializer::serialize_application_entries_to_json_file(filename, &apps)?;
    } else {
        serializer::serialize_application_entries_to_file(filename, &apps)?;
    }
    out.text_line("Success!");
    Ok(0)
}

fn process_uninstall_command(args: &[String], out: &Console) -> Result<i32, String> {
    if args.is_empty() {
        return Ok(show_invalid_syntax_error(out, "Missing path argument"));
    }

    let path = &args[0];
    if !std::path::Path::new(path).is_file() {
        return Ok(show_invalid_syntax_error(
            out,
            "Invalid path or missing list file",
        ));
    }

    let list = match UninstallList::read_from_file(path) {
        Ok(list) => {
            if list.filters.is_empty() {
                let message = "List is empty";
                return Ok(show_invalid_syntax_error(
                    out,
                    &format!(
                        "Invalid or damaged uninstall list file - \"{}\"\nError: {}\n",
                        path, message
                    ),
                ));
            }
            list
        }
        Err(err) => {
            let message = err.to_string();
            return Ok(show_invalid_syntax_error(
                out,
                &format!(
                    "Invalid or damaged uninstall list file - \"{}\"\nError: {}\n",
                    path, message
                ),
            ));
        }
    };

    let is_verbose = has_flag(args, "/V");
    let is_quiet = has_flag(args, "/Q");
    let is_unattended = has_flag(args, "/U");
    let is_dry_run = has_flag(args, "/N") || has_flag(args, "--dry-run");

    let junk_arg = args
        .iter()
        .find(|a| a.eq_ignore_ascii_case("/J") || starts_with_ci(a, "/J="))
        .cloned()
        .unwrap_or_default();
    let mut junk_confidence_level: Option<i32> = None;
    if !junk_arg.is_empty() {
        let mut parts = junk_arg.splitn(2, '=');
        let _ = parts.next();
        junk_confidence_level = Some(ConfidenceLevel::VeryGood as i32);
        if let Some(level) = parts.next() {
            match try_parse_confidence(level) {
                Some(parsed) => junk_confidence_level = Some(parsed),
                None => {
                    out.text_line(&format!(
                        "An invalid junk confidence level was passed: {}",
                        level
                    ));
                    show_help(out);
                    return Ok(1);
                }
            }
        }
    }

    if is_unattended && !is_dry_run {
        out.text_line("WARNING: Running in unattended mode. To abort press Ctrl+C or close the window.");
    }

    run_uninstall(
        list,
        is_quiet,
        is_unattended,
        is_verbose,
        is_dry_run,
        junk_confidence_level,
        out,
    )
}

#[allow(clippy::too_many_arguments)]
fn run_uninstall(
    list: UninstallList,
    is_quiet: bool,
    is_unattended: bool,
    is_verbose: bool,
    is_dry_run: bool,
    junk_confidence_level: Option<i32>,
    out: &Console,
) -> Result<i32, String> {
    if is_dry_run {
        out.text_line(
            "DRY RUN: Nothing will be uninstalled and no files or registry entries will be deleted.",
        );
    }

    out.text_line("Starting bulk uninstall...");
    let mut apps = query_apps(is_quiet, is_unattended, is_verbose, out)?;

    apps.retain(|a| list.test_entry(a) == Some(true));
    apps.sort_by(|a, b| {
        let al = a.display_name().to_lowercase();
        let bl = b.display_name().to_lowercase();
        al.cmp(&bl).then_with(|| a.display_name().cmp(&b.display_name()))
    });

    if apps.is_empty() {
        out.text_line("No applications matched the supplied uninstall list.");
        return Ok(if is_dry_run { 1 } else { 0 });
    }

    let names: Vec<String> = apps.iter().map(|x| x.display_name()).collect();
    out.text_line(&format!(
        "{} application(s) were matched by the list: {}",
        apps.len(),
        names.join("; ")
    ));

    if !is_dry_run {
        out.text_line("These applications will now be uninstalled PERMANENTLY.");
    }

    if !is_unattended && !is_dry_run {
        out.text_line("Do you want to continue? [Y]es/[N]o");
        let key = read_console_key()?;
        if key != 0x59 {
            // VK_Y
            return Ok(cancelled_by_user(out));
        }
    }

    out.text_line("Setting-up for the uninstall task...");
    let targets: Vec<Arc<BulkUninstallEntry>> = apps
        .iter()
        .map(|a| {
            Arc::new(BulkUninstallEntry::new(
                a.clone(),
                a.quiet_uninstall_possible(),
                UninstallStatus::Waiting,
            ))
        })
        .collect();
    let task = create_bulk_uninstall_task(
        targets,
        BulkUninstallConfiguration::new(false, is_quiet, is_dry_run, true, true),
    );

    let is_done = Arc::new(AtomicBool::new(false));
    {
        let task_cb = Arc::clone(&task);
        let is_done_cb = Arc::clone(&is_done);
        let out_cb = *out;
        task.set_on_status_changed(Some(Arc::new(move || {
            clear_current_console_line(&out_cb);

            let entries = task_cb.all_uninstallers_list();
            let running = entries.iter().filter(|x| x.is_running()).count();
            let waiting = entries
                .iter()
                .filter(|x| x.current_status() == UninstallStatus::Waiting)
                .count();
            let finished = entries.iter().filter(|x| x.finished()).count();
            let errors = entries
                .iter()
                .filter(|x| {
                    matches!(
                        x.current_status(),
                        UninstallStatus::Failed | UninstallStatus::Invalid
                    )
                })
                .count();
            out_cb.text_write(&format!(
                "Running: {}, Waiting: {}, Finished: {}, Failed: {}",
                running, waiting, finished, errors
            ));

            if task_cb.finished() {
                is_done_cb.store(true, Ordering::SeqCst);
                out_cb.text_line("");
                out_cb.text_line("Uninstall task Finished.");

                for error in entries.iter().filter(|x| {
                    x.current_status() != UninstallStatus::Completed && x.current_error().is_some()
                }) {
                    let message = error
                        .current_error()
                        .map(|e| e.message().to_string())
                        .unwrap_or_default();
                    out_cb.text_line(&format!(
                        "Error: {} - {}",
                        error.uninstaller_entry().display_name(),
                        message
                    ));
                }
            }
        })));
    }
    task.start();

    while !is_done.load(Ordering::SeqCst) {
        std::thread::sleep(Duration::from_millis(250));
    }

    if let Some(level) = junk_confidence_level {
        out.text_line(&format!(
            "Starting junk cleanup with a minimum confidence level of {}",
            confidence_display(level)
        ));
        if is_dry_run {
            out.text_line(
                "Note: The applications are still installed, so results may differ from the actual cleanup performed after they are uninstalled.",
            );
        }

        let app_arcs: Vec<Arc<ApplicationUninstallerEntry>> =
            apps.iter().cloned().map(Arc::new).collect();
        let noop: ListGenerationCallback = Arc::new(|_| Ok(()));
        let found = find_junk(&app_arcs, &apps, &noop);
        let remaining_junk: Vec<Arc<dyn IJunkResult>> = found
            .into_iter()
            .filter(|j| (j.confidence().get_confidence() as i32) >= level)
            .collect();

        if remaining_junk.is_empty() {
            out.text_line("No remaining junk found for any target applications.");
            if is_dry_run {
                out.text_line("Dry run finished. No changes were made.");
            }
            return Ok(0);
        }

        out.text_line(if is_dry_run {
            "The following junk items would be permanently deleted:"
        } else {
            "The following junk items will be permanently deleted:"
        });
        for junk in &remaining_junk {
            out.text_line(&junk_to_string(junk));
        }
        if !is_unattended && !is_dry_run {
            out.text_line("Do you want to continue? [Y]es/[N]o");
            let key = read_console_key()?;
            if key != 0x59 {
                return Ok(cancelled_by_user(out));
            }
        }

        for entry in &apps {
            let long_string = entry.to_long_string();
            let app_junk: Vec<&Arc<dyn IJunkResult>> = remaining_junk
                .iter()
                .filter(|j| {
                    j.application()
                        .is_some_and(|a| a.to_long_string() == long_string)
                })
                .collect();
            out.text_line(&format!(
                "{} Junk - {} Entries Found",
                entry.display_name(),
                app_junk.len()
            ));
            if !is_dry_run {
                for junk in app_junk {
                    let _ = junk.delete();
                }
            }
        }
    }

    if is_dry_run {
        out.text_line("Dry run finished. No changes were made.");
    }
    Ok(0)
}

fn junk_to_string(junk: &Arc<dyn IJunkResult>) -> String {
    let any = junk.as_any();
    if let Some(item) = any.downcast_ref::<FileSystemJunk>() {
        return item.to_string();
    }
    if let Some(item) = any.downcast_ref::<RegistryKeyJunk>() {
        return item.to_string();
    }
    if let Some(item) = any.downcast_ref::<RegistryValueJunk>() {
        return item.to_string();
    }
    if let Some(item) = any.downcast_ref::<RunProcessJunk>() {
        return item.to_string();
    }
    if let Some(item) = any.downcast_ref::<StartupJunkNode>() {
        return item.to_string();
    }
    format!("JunkResult - {}", junk.get_display_name())
}

fn clear_current_console_line(out: &Console) {
    if stdout_is_redirected() {
        out.text_line("");
        return;
    }
    #[cfg(windows)]
    unsafe {
        let Ok(handle) = GetStdHandle(STD_OUTPUT_HANDLE) else {
            return;
        };
        let mut info = CONSOLE_SCREEN_BUFFER_INFO::default();
        if GetConsoleScreenBufferInfo(handle, &mut info).is_ok() {
            let current_line_cursor = info.dwCursorPosition.Y;
            let _ = SetConsoleCursorPosition(
                handle,
                COORD {
                    X: 0,
                    Y: current_line_cursor,
                },
            );
            let width = i32::from(info.srWindow.Right) - i32::from(info.srWindow.Left) + 1;
            let width = width.max(0) as usize;
            out.text_write(&" ".repeat(width));
            let _ = SetConsoleCursorPosition(
                handle,
                COORD {
                    X: 0,
                    Y: current_line_cursor,
                },
            );
        }
    }
}

fn cancelled_by_user(out: &Console) -> i32 {
    out.text_line("Operation cancelled by the user.");
    1223
}

fn query_apps(
    is_quiet: bool,
    is_unattended: bool,
    is_verbose: bool,
    out: &Console,
) -> Result<Vec<ApplicationUninstallerEntry>, String> {
    configure_uninstall_tools();

    out.text_line("Looking for applications...");

    let result = if is_quiet || is_unattended {
        let callback: ListGenerationCallback = Arc::new(|_| Ok(()));
        get_uninstaller_entries(&callback).unwrap_or_default()
    } else {
        let previous_main: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
        let out_cb = *out;
        let callback: ListGenerationCallback = Arc::new(move |report: &ListGenerationProgress| {
            let mut previous = previous_main.lock().unwrap_or_else(|e| e.into_inner());
            if previous.as_deref() != Some(report.message.as_str()) {
                *previous = Some(report.message.clone());
                out_cb.text_line(&report.message);
            }
            drop(previous);
            if is_verbose {
                if let Some(inner) = &report.inner {
                    if !inner.message.is_empty() {
                        out_cb.text_write("-> ");
                        out_cb.text_line(&inner.message);
                    }
                }
            }
            Ok(())
        });
        get_uninstaller_entries(&callback).unwrap_or_default()
    };

    out.text_line(&format!("Found {} applications.", result.len()));
    Ok(result)
}

fn configure_uninstall_tools() {
    UninstallToolsGlobalConfig::set_scan_win_updates(false);
    UninstallToolsGlobalConfig::set_quiet_automatization_kill_stuck(true);
    UninstallToolsGlobalConfig::set_quiet_automatization(true);
    UninstallToolsGlobalConfig::set_use_quiet_uninstall_daemon(true);
    UninstallToolsGlobalConfig::set_auto_detect_custom_program_files(true);
    UninstallToolsGlobalConfig::set_enable_app_info_cache(false);
}

fn show_invalid_syntax_error(out: &Console, message: &str) -> i32 {
    out.text_line(&format!("Invalid command syntax. {}", message));
    87
}

fn has_flag(args: &[String], flag: &str) -> bool {
    args.iter().any(|x| x.eq_ignore_ascii_case(flag))
}

fn starts_with_ci(value: &str, prefix: &str) -> bool {
    string_ext::starts_with(value, prefix, Comparison::OrdinalIgnoreCase)
}

fn get_format_argument(args: &[String]) -> Option<String> {
    for arg in args {
        if starts_with_ci(arg, "/F=") {
            return Some(arg[3..].to_string());
        }
        if starts_with_ci(arg, "--format=") {
            return Some(arg[9..].to_string());
        }
    }
    None
}

fn is_supported_format(format: &str) -> bool {
    format.eq_ignore_ascii_case("json") || format.eq_ignore_ascii_case("xml")
}

fn try_parse_confidence(text: &str) -> Option<i32> {
    let trimmed = text.trim();
    match trimmed {
        "Unknown" => Some(ConfidenceLevel::Unknown as i32),
        "Bad" => Some(ConfidenceLevel::Bad as i32),
        "Questionable" => Some(ConfidenceLevel::Questionable as i32),
        "Good" => Some(ConfidenceLevel::Good as i32),
        "VeryGood" => Some(ConfidenceLevel::VeryGood as i32),
        _ => trimmed.parse::<i32>().ok(),
    }
}

fn confidence_display(value: i32) -> String {
    match value {
        0 => "Unknown".to_string(),
        5 => "Bad".to_string(),
        7 => "Questionable".to_string(),
        9 => "Good".to_string(),
        12 => "VeryGood".to_string(),
        other => other.to_string(),
    }
}

fn truncate_units(text: &str, max: usize) -> Vec<u16> {
    text.encode_utf16().take(max).collect()
}

fn pad_units_owned(mut units: Vec<u16>, width: usize) -> Vec<u16> {
    while units.len() < width {
        units.push(0x0020);
    }
    units
}

fn pad_units(text: &str, width: usize) -> Vec<u16> {
    pad_units_owned(text.encode_utf16().collect(), width)
}
