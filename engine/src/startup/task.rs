//! Port of `UninstallTools/Startup/Task/*`.

use std::path::Path;

use app_model::localisation;
use app_model::startup::{StartupEntryBase, StartupKind};
use kloc_tools::tools::process_start_command::ProcessStartCommand;

use crate::startup::fill_information_from_file;

#[cfg(windows)]
fn task_service() -> Option<windows::Win32::System::TaskScheduler::ITaskService> {
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
    use windows::Win32::System::TaskScheduler::{ITaskService, TaskScheduler};
    use windows::Win32::System::Variant::VARIANT;

    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let service: ITaskService =
            CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER).ok()?;
        let empty = VARIANT::default();
        service
            .Connect(&empty, &empty, &empty, &empty)
            .ok()?;
        Some(service)
    }
}

#[cfg(not(windows))]
fn task_service() -> Option<()> {
    None
}

/// `TaskEntryFactory.GetTaskStartupEntries`.
pub fn get_task_startup_entries() -> Vec<StartupEntryBase> {
    let mut out = Vec::new();
    #[cfg(windows)]
    {
        use windows::core::BSTR;
        use windows::Win32::System::TaskScheduler::IRegisteredTaskCollection;

        let Some(service) = task_service() else {
            return out;
        };
        let Ok(root) = (unsafe { service.GetFolder(&BSTR::from("\\")) }) else {
            return out;
        };
        let Ok(tasks) = (unsafe { root.GetTasks(0) }) else {
            return out;
        };
        let count = unsafe { tasks.Count() }.unwrap_or(0);
        for i in 1..=count {
            use windows::Win32::System::Variant::VARIANT;
            let Ok(task) = (unsafe { tasks.get_Item(&VARIANT::from(i)) }) else {
                continue;
            };
            let Ok(xml) = (unsafe { task.Xml() }) else {
                continue;
            };
            let xml = xml.display().to_string();
            let Ok(name) = (unsafe { task.Name() }) else {
                continue;
            };
            let name = name.display().to_string();
            let Ok(path) = (unsafe { task.Path() }) else {
                continue;
            };
            let path = path.display().to_string();
            let enabled = unsafe { task.Enabled() }
                .map(|b| b.as_bool())
                .unwrap_or(false);
            let Ok(actions) = parse_actions(&xml) else {
                continue;
            };
            for (command, arguments) in actions {
                if command.is_empty() {
                    continue;
                }
                let cmd_command =
                    ProcessStartCommand::with_args(command.clone(), arguments.clone());
                let mut entry = StartupEntryBase::default();
                entry.program_name = Some(name.clone());
                entry.command = Some(cmd_command.to_command_line());
                entry.command_file_path = Some(expand_env_vars(&cmd_command.file_name));
                entry.parent_long_name = Some(format!(
                    "{}{}",
                    localisation::STARTUP_SHORT_NAME_TASK,
                    path
                ));
                entry.entry_long_name = Some(name.clone());
                entry.kind = StartupKind::Task {
                    task_path: path.clone(),
                    task_xml: xml.clone(),
                    enabled,
                };
                entry.disabled = !enabled;
                if let Some(cmd) = entry.command_file_path.clone() {
                    fill_information_from_file(&mut entry, &cmd);
                }
                out.push(entry);
            }
        }
        let _ = std::ptr::addr_of!(count);
        let _: Option<IRegisteredTaskCollection> = None;
    }
    out
}

/// `Environment.ExpandEnvironmentVariables`.
pub(crate) fn expand_env_vars(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let bytes: Vec<char> = input.chars().collect();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == '%' {
            if let Some(end_rel) = bytes[i + 1..].iter().position(|&c| c == '%') {
                let end = i + 1 + end_rel;
                let name: String = bytes[i + 1..end].iter().collect();
                if !name.is_empty() {
                    let value = std::env::var_os(&name)
                        .map(|v| v.to_string_lossy().to_string());
                    if let Some(value) = value {
                        out.push_str(&value);
                        i = end + 1;
                        continue;
                    }
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    out
}

/// Extracts `(Command, Arguments)` pairs from the task XML's `Actions`
/// element (namespace-agnostic).
fn parse_actions(xml: &str) -> Result<Vec<(String, String)>, ()> {
    use quick_xml::events::Event;
    use quick_xml::Reader;

    let mut reader = Reader::from_str(xml);
    let mut buf = Vec::new();
    let mut actions: Vec<(String, String)> = Vec::new();
    let mut in_actions = false;
    let mut current_action: Option<(Option<String>, Option<String>)> = None;
    let mut field: Option<&'static str> = None;
    let mut namespace = String::new();

    // Grab the root namespace to optionally match prefixed names.
    if let Ok(Event::Start(e)) = reader.read_event_into(&mut buf) {
        if let Ok(Some(ns)) = e.try_get_attribute("xmlns") {
            namespace = ns.value.to_string();
        }
    }
    let _ = namespace;
    buf.clear();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let local = local_name(e.name().as_ref());
                if local == "Actions" {
                    in_actions = true;
                } else if in_actions && current_action.is_none() {
                    current_action = Some((None, None));
                } else if in_actions {
                    match local.as_str() {
                        "Command" => field = Some("Command"),
                        "Arguments" => field = Some("Arguments"),
                        _ => {}
                    }
                }
            }
            Ok(Event::Text(t)) if in_actions => {
                if let Some(f) = field {
                    let text = quick_xml::escape::unescape(t.as_ref())
                        .map(|c| c.into_owned())
                        .unwrap_or_default();
                    if let Some(action) = current_action.as_mut() {
                        match f {
                            "Command" => action.0 = Some(text),
                            "Arguments" => action.1 = Some(text),
                            _ => {}
                        }
                    }
                }
            }
            Ok(Event::End(e)) => {
                let local = local_name(e.name().as_ref());
                if local == "Actions" {
                    in_actions = false;
                } else if field.is_some() && (local == "Command" || local == "Arguments") {
                    field = None;
                } else if in_actions && current_action.is_some() {
                    let action = current_action.take().unwrap();
                    actions.push((action.0.unwrap_or_default(), action.1.unwrap_or_default()));
                }
            }
            Ok(Event::Eof) => break,
            Err(_) => return Err(()),
            _ => {}
        }
        buf.clear();
    }
    Ok(actions)
}

fn local_name(name: &str) -> String {
    match name.rsplit_once(':') {
        Some((_, local)) => local.to_string(),
        None => name.to_string(),
    }
}

fn split_task_path(task_path: &str) -> (String, String) {
    match task_path.rfind('\\') {
        Some(0) => ("\\".to_string(), task_path[1..].to_string()),
        Some(idx) => (task_path[..idx].to_string(), task_path[idx + 1..].to_string()),
        None => ("\\".to_string(), task_path.to_string()),
    }
}

pub fn set_disabled(entry: &mut StartupEntryBase, disabled: bool) {
    #[cfg(windows)]
    {
        use windows::core::BSTR;
        use windows::Win32::Foundation::VARIANT_BOOL;

        let StartupKind::Task { ref task_path, enabled, .. } = entry.kind else {
            return;
        };
        let task_path = task_path.clone();
        let Some(service) = task_service() else {
            entry.disabled = disabled;
            return;
        };
        let (folder, name) = split_task_path(&task_path);
        let Ok(folder_obj) = (unsafe { service.GetFolder(&BSTR::from(folder.as_str())) }) else {
            return;
        };
        let Ok(task) = (unsafe { folder_obj.GetTask(&BSTR::from(name.as_str())) }) else {
            return;
        };
        if unsafe { task.SetEnabled(VARIANT_BOOL(if !disabled { -1 } else { 0 })) }
            .is_ok()
        {
            entry.kind = match entry.kind.clone() {
                StartupKind::Task {
                    task_path,
                    task_xml,
                    ..
                } => StartupKind::Task {
                    task_path,
                    task_xml,
                    enabled: !disabled,
                },
                other => other,
            };
            entry.disabled = disabled;
        }
        let _ = enabled;
    }
    #[cfg(not(windows))]
    {
        let _ = (entry, disabled);
    }
}

pub fn delete_entry(entry: &mut StartupEntryBase) {
    #[cfg(windows)]
    {
        use windows::core::BSTR;

        let StartupKind::Task { ref task_path, .. } = entry.kind else {
            return;
        };
        let task_path = task_path.clone();
        let Some(service) = task_service() else {
            return;
        };
        let (folder, name) = split_task_path(&task_path);
        if let Ok(folder_obj) = unsafe { service.GetFolder(&BSTR::from(folder.as_str())) } {
            let _ = unsafe { folder_obj.DeleteTask(&BSTR::from(name.as_str()), 0) };
        }
    }
    #[cfg(not(windows))]
    {
        let _ = entry;
    }
}

pub fn still_exists(entry: &StartupEntryBase) -> bool {
    #[cfg(windows)]
    {
        use windows::core::BSTR;
        use windows::Win32::System::TaskScheduler::ITaskFolder;

        let Some(name) = entry.entry_long_name.as_deref() else {
            return false;
        };
        let Some(service) = task_service() else {
            return false;
        };
        let Ok(root) = (unsafe { service.GetFolder(&BSTR::from("\\")) }) else {
            return false;
        };
        fn search(folder: &ITaskFolder, name: &str, depth: u32) -> bool {
            use windows::core::BSTR;
            use windows::Win32::System::Variant::VARIANT;
            if depth > 16 {
                return false;
            }
            if let Ok(tasks) = unsafe { folder.GetTasks(0) } {
                let count = unsafe { tasks.Count() }.unwrap_or(0);
                for i in 1..=count {
                    if let Ok(t) = unsafe { tasks.get_Item(&VARIANT::from(i)) } {
                        if unsafe { t.Name() }
                            .map(|n| n.display().to_string() == name)
                            .unwrap_or(false)
                        {
                            return true;
                        }
                    }
                }
            }
            let _ = BSTR::new();
            false
        }
        search(&root, name, 0)
    }
    #[cfg(not(windows))]
    {
        let _ = entry;
        false
    }
}

pub fn create_backup(entry: &mut StartupEntryBase, backup_path: &str) {
    let StartupKind::Task { task_xml, .. } = &entry.kind else {
        return;
    };
    let name = entry.entry_long_name.as_deref().unwrap_or("");
    let target = Path::new(backup_path).join(format!(
        "{} - {}.xml",
        localisation::STARTUP_SHORT_NAME_TASK,
        name
    ));
    let _ = std::fs::write(target, task_xml.as_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_task_actions() {
        let xml = r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <Actions Context="Author">
    <Exec>
      <Command>C:\Program Files\App\app.exe</Command>
      <Arguments>--background</Arguments>
    </Exec>
  </Actions>
</Task>"#;
        let actions = parse_actions(xml).unwrap();
        assert_eq!(
            actions,
            vec![(
                r"C:\Program Files\App\app.exe".to_string(),
                "--background".to_string()
            )]
        );
    }

    #[test]
    fn expands_env_vars_known_and_unknown() {
        let out = expand_env_vars("%SystemDrive%\\x\\%NOPE_UNKNOWN%");
        assert!(out.ends_with("\\x\\%NOPE_UNKNOWN%"));
        assert!(!out.starts_with('%'));
    }

    #[test]
    fn splits_task_paths() {
        assert_eq!(
            split_task_path(r"\Microsoft\Task"),
            (r"\Microsoft".to_string(), "Task".to_string())
        );
        assert_eq!(split_task_path(r"\Task"), ("\\".to_string(), "Task".to_string()));
    }
}
