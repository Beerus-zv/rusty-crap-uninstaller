//! Port of `Automation/AutomatedUninstallManager.cs`.

use std::fmt;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use kloc_tools::tools::process_tools;
use kloc_tools::tools::ProcessStartCommand;
use windows::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, SetWindowPos, SM_CXSCREEN, SM_CYSCREEN, SWP_NOSIZE, SWP_NOZORDER,
};

use crate::automation::handler::log_console_line;
use crate::automation::uia::{Element, Uia};
use crate::localization::{self, format_template, Strings};
use crate::process::{self, Process};

const NSIS_REBOOT_NOW_RADIO_AUTOMATION_ID: &str = "1203";
const NSIS_REBOOT_LATER_RADIO_AUTOMATION_ID: &str = "1204";
const NSIS_FORWARD_AUTOMATION_ID: &str = "1";
const NSIS_CANCEL_AUTOMATION_ID: &str = "2";
const NSIS_YES_AUTOMATION_ID: &str = "6";
const NSIS_NO_AUTOMATION_ID: &str = "7";

const GOOD_RADIO_IDS: &[&str] = &[NSIS_REBOOT_LATER_RADIO_AUTOMATION_ID];
const BAD_RADIO_IDS: &[&str] = &[NSIS_REBOOT_NOW_RADIO_AUTOMATION_ID];
const BAD_BUTTON_IDS: &[&str] = &[NSIS_NO_AUTOMATION_ID];
const CANCEL_BUTTON_IDS: &[&str] = &[NSIS_CANCEL_AUTOMATION_ID];
const GOOD_BUTTON_IDS: &[&str] = &[NSIS_FORWARD_AUTOMATION_ID, NSIS_YES_AUTOMATION_ID];
const CONTROL_BOX_BUTTON_IDS: &[&str] = &["Minimize", "Maximize", "Close"];

const BUTTON_CONTROL_TYPE: i32 = 50000;
const RADIO_BUTTON_CONTROL_TYPE: i32 = 50013;

const WAIT_FOR_WINDOW_MAX_TIMEOUTS: u32 = 60;
const WAIT_UNTIL_CLICKABLE_TIMEOUT_MS: u64 = 1000;
const RETRY_INTERVAL_MS: u64 = 100;
const RETRY_TIMEOUT_MESSAGE: &str = "Timeout occurred in retry";
const SINGLE_OR_DEFAULT_MULTIPLE: &str = "Sequence contains more than one matching element";
const NSIS_PROCESS_NOT_FOUND: &str = "Could not find NSIS uninstaller process";

static HIDE_AUTOMATIZED_WINDOWS: AtomicBool = AtomicBool::new(true);

/// Raised when automation fails. Mirrors `AutomatedUninstallException`.
#[derive(Debug, Clone)]
pub struct AutomatedUninstallError {
    /// `Exception.Message` (outer, localized).
    pub message: String,
    /// `Exception.InnerException.Message`, when present.
    pub inner_message: Option<String>,
    #[allow(dead_code)] // AutomatedUninstallException.UninstallerCommand, kept for parity
    pub uninstaller_command: String,
    pub uninstaller_pid: Option<u32>,
}

impl fmt::Display for AutomatedUninstallError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

/// `AutomatedUninstallManager.HideAutomatizedWindows`.
pub fn hide_automatized_windows() -> bool {
    HIDE_AUTOMATIZED_WINDOWS.load(Ordering::SeqCst)
}

/// Sets `HideAutomatizedWindows`. Workers pick up the new value at their
/// next loop point (mirrors the C# change event without sharing elements
/// across threads).
pub fn set_hide_automatized_windows(value: bool) {
    HIDE_AUTOMATIZED_WINDOWS.store(value, Ordering::SeqCst);
}

fn strings() -> &'static Strings {
    localization::current_strings()
}

fn fmt1(template: &str, arg: &str) -> String {
    format_template(template, &[arg.to_string()])
}

fn is_invariant_ignore_case_eq(a: &str, b: &str) -> bool {
    if a.is_ascii() && b.is_ascii() {
        a.eq_ignore_ascii_case(b)
    } else {
        a.to_lowercase() == b.to_lowercase()
    }
}

/// `AutomatedUninstallManager.UninstallNsisQuietly`.
pub fn uninstall_nsis_quietly(
    uninstaller_command: &str,
    status_callback: &dyn Fn(&str) -> Result<(), String>,
) -> Result<(), AutomatedUninstallError> {
    let mut pr: Option<Process> = None;
    let mut app_pid: Option<u32> = None;

    let mut run = || -> Result<u32, String> {
        let start_cmd = process_tools::separate_args_from_command(uninstaller_command)
            .map_err(|e| e.to_string())?;
        let ProcessStartCommand {
            file_name,
            arguments,
        } = start_cmd;
        let launched = process::start_uninstaller(&file_name, &arguments)?;
        let Some(proc_handle) = launched else {
            return Err(strings().message_automation_process_failed_to_start.to_string());
        };

        // NSIS uninstallers are first extracted by the executable to a
        // temporary directory, and then ran from there. Wait for the
        // extracting exe to close and grab the child process it started.
        status_callback(strings().message_automation_waiting_for_nsis_extraction)?;
        proc_handle.wait();
        let pid = proc_handle.pid();
        let child = process::get_child_processes(pid).into_iter().next().unwrap_or(0);
        pr = Some(proc_handle);

        if child != 0 {
            Ok(child)
        } else {
            // NSIS naming scheme [A-Z]u_, pick the most recently started one.
            match process::find_nsis_uninstaller() {
                Some(pid) => Ok(pid),
                None => Err(NSIS_PROCESS_NOT_FOUND.to_string()),
            }
        }
    };

    match run() {
        Ok(pid) => {
            app_pid = Some(pid);
        }
        Err(inner) => {
            let process_pid = app_pid
                .and_then(|pid| Process::from_pid(pid).ok().map(|p| p.pid()))
                .or_else(|| pr.as_ref().map(|p| p.pid()));
            return Err(AutomatedUninstallError {
                message: strings().message_automation_failed.to_string(),
                inner_message: Some(inner),
                uninstaller_command: uninstaller_command.to_string(),
                uninstaller_pid: process_pid,
            });
        }
    }

    if let Some(pid) = app_pid {
        automatize_application(pid, status_callback)?;
    }
    Ok(())
}

/// `AutomatedUninstallManager.AutomatizeApplication` for an attached pid.
pub fn automatize_application(
    app_pid: u32,
    status_callback: &dyn Fn(&str) -> Result<(), String>,
) -> Result<(), AutomatedUninstallError> {
    let app = match Process::from_pid(app_pid) {
        Ok(p) => p,
        Err(inner) => {
            return Err(AutomatedUninstallError {
                message: strings().message_automation_failed.to_string(),
                inner_message: Some(inner),
                uninstaller_command: String::new(),
                uninstaller_pid: None,
            });
        }
    };

    let run = || -> Result<(), String> {
        let uia = Rc::new(Uia::new().map_err(|e| e.to_string())?);
        let app_name = process::process_name_by_pid(app_pid).unwrap_or_default();
        status_callback(&fmt1(strings().message_automation_app_attached, &app_name))?;

        wait_for_application(app_pid);

        let mut seen_windows: Vec<String> = Vec::new();

        while !app.has_exited() {
            status_callback(strings().message_automation_window_searching)?;
            // NSIS uninstallers always have only one window open (by default).
            let windows = Element::top_level_windows(&uia, app_pid);
            set_window_visibility(&windows, hide_automatized_windows());

            let Some(target) = windows.first().cloned() else {
                std::thread::sleep(Duration::from_millis(1000));
                continue;
            };

            status_callback(&fmt1(
                strings().message_automation_window_found,
                &target.name(),
            ))?;
            wait_for_window(&target);

            while target.is_available() && target.is_enabled() {
                try_click_next_nsis_button(&target, status_callback)?;
                wait_for_window(&target);

                process_nsis_popups(
                    &uia,
                    app_pid,
                    &target,
                    &mut seen_windows,
                    status_callback,
                )?;
            }
            status_callback(strings().message_automation_window_closed)?;

            wait_for_application(app_pid);
        }
        Ok(())
    };

    match run() {
        Ok(()) => Ok(()),
        Err(inner) => {
            let live_process = Process::from_pid(app_pid).ok();
            let exited = app.has_exited()
                || live_process
                    .as_ref()
                    .map(|p| p.has_exited())
                    .unwrap_or(false);
            if exited {
                return Ok(());
            }
            Err(AutomatedUninstallError {
                message: strings().message_automation_failed.to_string(),
                inner_message: Some(inner),
                uninstaller_command: String::new(),
                uninstaller_pid: live_process.as_ref().map(|p| p.pid()),
            })
        }
    }
}

/// Moves every tracked window off-screen (hide) or to the primary screen
/// center (show), mirroring `SetWindowVisibility`.
fn set_window_visibility(windows: &[Element], hide: bool) {
    // SAFETY: GetSystemMetrics is a pure query.
    let (screen_w, screen_h) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
    for window in windows {
        let hwnd = window.native_window_handle();
        if hwnd == 0 {
            continue;
        }
        let hwnd = windows::Win32::Foundation::HWND(hwnd as *mut core::ffi::c_void);
        if hide {
            // Move window mostly off-screen. A part has to stay on some
            // screen for UIA to keep working.
            let x = screen_w - 1;
            let y = screen_h - 1;
            // SAFETY: hwnd is a live window handle.
            if let Err(e) = unsafe {
                SetWindowPos(hwnd, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER)
            } {
                log_console_line(&e.to_string());
            }
        } else {
            let b = window.bounding_rectangle();
            let width = b.right - b.left;
            let height = b.bottom - b.top;
            let x = screen_w / 2 - width / 2;
            let y = screen_h / 2 - height / 2;
            // SAFETY: hwnd is a live window handle.
            if let Err(e) = unsafe {
                SetWindowPos(hwnd, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER)
            } {
                log_console_line(&e.to_string());
            }
        }
    }
}

/// `WaitForApplication`: wait until the process accepts input, then 100 ms.
fn wait_for_application(pid: u32) {
    process::wait_for_input_idle(pid);
    std::thread::sleep(Duration::from_millis(100));
}

/// `Retry.WhileFalse(..., throwOnTimeout: true)` with default interval.
fn wait_until_clickable(target: &Element, timeout_ms: u64) -> Result<(), String> {
    let start = Instant::now();
    loop {
        if target.try_get_clickable_point() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(RETRY_INTERVAL_MS));
        if start.elapsed().as_millis() as u64 >= timeout_ms {
            return Err(RETRY_TIMEOUT_MESSAGE.to_string());
        }
    }
}

/// `WaitForWindow`: wait for at most 60 clickable attempts, then 100 ms.
fn wait_for_window(target: &Element) {
    let mut total_timeouts = 0u32;
    while target.is_available()
        && target.is_enabled()
        && total_timeouts < WAIT_FOR_WINDOW_MAX_TIMEOUTS
    {
        match wait_until_clickable(target, WAIT_UNTIL_CLICKABLE_TIMEOUT_MS) {
            Ok(()) => break,
            Err(_) => total_timeouts += 1,
        }
    }
    std::thread::sleep(Duration::from_millis(100));
}

/// `ProcessNsisPopups`.
fn process_nsis_popups(
    uia: &Rc<Uia>,
    app_pid: u32,
    main_window: &Element,
    seen_windows: &mut Vec<String>,
    status_callback: &dyn Fn(&str) -> Result<(), String>,
) -> Result<(), String> {
    // Check for popups, they are opened as an extra window.
    let current_windows = Element::top_level_windows(uia, app_pid);
    let others: Vec<Element> = current_windows
        .into_iter()
        .filter(|x| !x.equals(main_window))
        .collect();
    let mut popup_window = match others.len() {
        0 => None,
        1 => others.into_iter().next(),
        _ => return Err(SINGLE_OR_DEFAULT_MULTIPLE.to_string()),
    };

    if popup_window.is_none() {
        popup_window = main_window.modal_windows().into_iter().next();
        if popup_window.is_none() {
            return Ok(());
        }
    }
    let popup = popup_window.expect("checked above");

    let child_names: Vec<String> = popup.all_children().iter().map(|x| x.name()).collect();
    let rect = popup.bounding_rectangle();
    let actual_width = rect.right - rect.left;
    let actual_height = rect.bottom - rect.top;
    let footprint = format!(
        "{}{}{}{}",
        child_names.join(";"),
        popup.name(),
        actual_width,
        actual_height
    );
    if seen_windows.contains(&footprint) {
        return Err(strings().message_automation_popup_recurring_found.to_string());
    }
    seen_windows.push(footprint);
    status_callback(&fmt1(
        strings().message_automation_popup_found,
        &popup.name(),
    ))?;

    // C# condition is `while (!popupWindow.IsAvailable)`; kept as written.
    while !popup.is_available() {
        try_click_next_nsis_button(&popup, status_callback)?;

        process::wait_for_input_idle(app_pid);
        wait_until_clickable(&popup, WAIT_UNTIL_CLICKABLE_TIMEOUT_MS)?;
        std::thread::sleep(Duration::from_millis(100));
    }
    status_callback(strings().message_automation_popup_closed)?;
    Ok(())
}

fn element_in(buttons: &[Element], candidate: &Element) -> bool {
    buttons.iter().any(|b| b.equals(candidate))
}

fn filter_buttons_by_name(buttons: &[Element], button_names: &[String]) -> Vec<Element> {
    let mut out = Vec::new();
    for button_name in button_names {
        if let Some(found) = buttons
            .iter()
            .find(|x| is_invariant_ignore_case_eq(&x.name(), button_name))
        {
            out.push(found.clone());
        }
    }
    out
}

fn filter_buttons_by_id(buttons: &[Element], button_ids: &[&str]) -> Vec<Element> {
    let mut out = Vec::new();
    for button_id in button_ids {
        if let Some(found) = buttons
            .iter()
            .find(|x| is_invariant_ignore_case_eq(&x.automation_id(), button_id))
        {
            out.push(found.clone());
        }
    }
    out
}

fn not_control_box_button(x: &Element) -> bool {
    let id = x.automation_id();
    !CONTROL_BOX_BUTTON_IDS.iter().any(|y| id == *y)
}

/// `TryClickNextNsisButton`.
fn try_click_next_nsis_button(
    target: &Element,
    status_callback: &dyn Fn(&str) -> Result<(), String>,
) -> Result<(), String> {
    status_callback("Looking for buttons to press...")?;

    let all_buttons = target.find_all_children_by_type(BUTTON_CONTROL_TYPE);
    let filtered_buttons: Vec<Element> = all_buttons
        .iter()
        .filter(|x| x.is_enabled())
        .filter(|x| not_control_box_button(x))
        .cloned()
        .collect();

    let good_names = localization::auto_good_button_names();
    let cancel_names = localization::auto_cancel_button_names();
    let bad_names = localization::auto_bad_button_names();

    let mut cancel_buttons = filter_buttons_by_name(&filtered_buttons, cancel_names);
    let by_id_cancels = filter_buttons_by_id(&filtered_buttons, CANCEL_BUTTON_IDS);
    let good_by_name = filter_buttons_by_name(&filtered_buttons, good_names);
    let bad_by_name = filter_buttons_by_name(&filtered_buttons, bad_names);
    for b in by_id_cancels {
        if !element_in(&good_by_name, &b) && !element_in(&bad_by_name, &b) {
            cancel_buttons.push(b);
        }
    }

    let filtered_buttons: Vec<Element> = filtered_buttons
        .into_iter()
        .filter(|b| !element_in(&cancel_buttons, b))
        .collect();

    let mut bad_buttons = filter_buttons_by_id(&filtered_buttons, BAD_BUTTON_IDS);
    bad_buttons.extend(filter_buttons_by_name(&filtered_buttons, bad_names));

    let applicable_buttons: Vec<Element> = if filtered_buttons.len() == 1 {
        filtered_buttons.clone()
    } else {
        filtered_buttons
            .iter()
            .filter(|b| !element_in(&bad_buttons, b))
            .cloned()
            .collect()
    };

    if applicable_buttons.is_empty() {
        return Ok(());
    }

    let mut next_button = filter_buttons_by_name(&applicable_buttons, good_names)
        .into_iter()
        .chain(filter_buttons_by_id(&applicable_buttons, GOOD_BUTTON_IDS))
        .next();

    if next_button.is_none() {
        if applicable_buttons.len() == 1
            && !cancel_buttons.is_empty()
            && all_buttons.iter().all(|x| x.is_enabled())
        {
            // If there is only one valid button, and the rest are cancel
            // buttons, assume the valid button is the correct choice.
            next_button = applicable_buttons.into_iter().next();
        } else {
            return Ok(());
        }
    }

    if let Some(next) = next_button {
        process_radio_buttons(target, status_callback)?;

        status_callback(&fmt1(
            strings().message_automation_clicking_button,
            &next.automation_id(),
        ))?;
        // Finally press the button, doesn't require messing with the mouse.
        target.focus();
        next.focus();
        next.key_in_return();
    }
    Ok(())
}

/// `ProcessRadioButtons`.
fn process_radio_buttons(
    target: &Element,
    status_callback: &dyn Fn(&str) -> Result<(), String>,
) -> Result<(), String> {
    let all_radios = target.find_all_children_by_type(RADIO_BUTTON_CONTROL_TYPE);
    if all_radios.is_empty() {
        return Ok(());
    }

    status_callback(&fmt1(
        strings().message_automation_found_buttons,
        &all_radios.len().to_string(),
    ))?;

    // Select all known good radio buttons first.
    let good_radios: Vec<&Element> = all_radios
        .iter()
        .filter(|x| {
            GOOD_RADIO_IDS
                .iter()
                .any(|y| is_invariant_ignore_case_eq(&x.automation_id(), y))
        })
        .collect();

    for radio_button in good_radios {
        if radio_button.is_enabled() {
            status_callback(&fmt1(
                strings().message_automation_selecting_good_button,
                &radio_button.name(),
            ))?;
            radio_button.set_checked(true)?;
        }
    }

    // If any known bad radio buttons are still enabled, select other,
    // non-bad buttons.
    let bad_radios: Vec<&Element> = all_radios
        .iter()
        .filter(|x| {
            BAD_RADIO_IDS
                .iter()
                .any(|y| is_invariant_ignore_case_eq(&x.automation_id(), y))
        })
        .collect();

    if bad_radios
        .iter()
        .any(|x| x.is_enabled() && x.is_checked().unwrap_or(false))
    {
        for not_bad_radio in all_radios.iter() {
            if bad_radios.iter().any(|b| (*b).equals(not_bad_radio)) {
                continue;
            }
            if not_bad_radio.is_enabled() {
                status_callback(&fmt1(
                    strings().message_automation_selecting_not_bad_button,
                    &not_bad_radio.name(),
                ))?;
                not_bad_radio.set_checked(true)?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hide_flag_defaults_true_and_toggles() {
        // Reset to the C# initial value for this assertion.
        set_hide_automatized_windows(true);
        assert!(hide_automatized_windows());
        set_hide_automatized_windows(false);
        assert!(!hide_automatized_windows());
        set_hide_automatized_windows(true);
    }

    #[test]
    fn case_insensitive_comparison() {
        assert!(is_invariant_ignore_case_eq("1204", "1204"));
        assert!(!is_invariant_ignore_case_eq("1204", "1203"));
        assert!(is_invariant_ignore_case_eq("Cancel", "cancel"));
    }

    #[test]
    fn format_replaces_placeholders() {
        assert_eq!(format_template("Found {0} of {1}", &["3".into(), "x".into()]), "Found 3 of x");
    }
}
