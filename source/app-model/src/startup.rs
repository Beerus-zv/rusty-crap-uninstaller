//! Port of the data half of `UninstallTools/Startup/StartupEntryBase.cs` and
//! the concrete startup entry records. Factories and managers live in `engine`.

use kloc_tools::tools::path_tools;
use kloc_tools::tools::process_start_command::ProcessStartCommand;

/// Which concrete subclass the entry corresponds to.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum StartupKind {
    /// `Startup.Normal.StartupEntry` (Startup folder link or Run/RunOnce value).
    #[default]
    Normal,
    /// `Startup.Browser.BrowserHelperEntry`.
    Browser { is_wow: bool },
    /// `Startup.Service.ServiceEntry`.
    Service,
    /// `Startup.Task.TaskEntry`.
    Task {
        /// `task.Path` (folder path used for deletion / display).
        task_path: String,
        /// `task.Xml` (backup contents).
        task_xml: String,
        /// `task.Enabled` cached at scan time.
        enabled: bool,
    },
}

#[derive(Debug, Clone, Default)]
pub struct StartupEntryBase {
    pub command: Option<String>,
    pub command_file_path: Option<String>,
    pub company: Option<String>,
    pub disabled: bool,
    pub program_name: Option<String>,
    pub program_name_trimmed: Option<String>,
    pub parent_short_name: Option<String>,
    pub parent_long_name: Option<String>,
    pub entry_long_name: Option<String>,

    /// `StartupEntry.AllUsersStore`.
    pub all_users: bool,
    /// `StartupEntry.BackupPath`.
    pub backup_path: Option<String>,
    /// `StartupEntry.IsRegKey`.
    pub is_reg_key: bool,
    /// `StartupEntry.IsRunOnce`.
    pub is_run_once: bool,
    /// Concrete kind of the entry.
    pub kind: StartupKind,
}

impl StartupEntryBase {
    /// `ParentLongName != null && EntryLongName != null ? GenerousCombine(...) : null`.
    pub fn full_long_name(&self) -> Option<String> {
        match (&self.parent_long_name, &self.entry_long_name) {
            (Some(parent), Some(entry)) => path_tools::generous_combine(parent, entry).ok(),
            _ => None,
        }
    }

    /// `ToLongString` — `StartupEntry` overrides with ParentLongName included;
    /// other subclasses use the base format.
    pub fn to_long_string(&self) -> String {
        if self.kind == StartupKind::Normal {
            format!(
                "{} | {} | {} | {}",
                self.program_name.as_deref().unwrap_or(""),
                self.company.as_deref().unwrap_or(""),
                self.parent_long_name.as_deref().unwrap_or(""),
                self.command.as_deref().unwrap_or("")
            )
        } else {
            format!(
                "{} | {} | {}",
                self.program_name.as_deref().unwrap_or(""),
                self.company.as_deref().unwrap_or(""),
                self.command.as_deref().unwrap_or("")
            )
        }
    }

    /// `ToString`: `FullLongName ?? ProgramName ?? Command`.
    pub fn to_string_display(&self) -> Option<String> {
        self.full_long_name()
            .or_else(|| self.program_name.clone())
            .or_else(|| self.command.clone())
    }

    /// `FullLongName ?? ProgramName ?? Command`.
    pub fn to_display_string(&self) -> Option<String> {
        self.to_string_display()
    }

    /// `ProcessCommandString` from the base class.
    pub fn process_command_string(command: Option<&str>) -> Option<String> {
        let command = command?;
        if command.is_empty() {
            return None;
        }
        ProcessStartCommand::try_parse(command).map(|c| c.file_name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_string_falls_back_in_order() {
        let mut e = StartupEntryBase::default();
        e.command = Some("cmd /c".to_string());
        assert_eq!(e.to_display_string().as_deref(), Some("cmd /c"));
        e.program_name = Some("cmd".to_string());
        assert_eq!(e.to_display_string().as_deref(), Some("cmd"));
        e.parent_long_name = Some("HKCU\\Run".to_string());
        e.entry_long_name = Some("Updater".to_string());
        assert_eq!(
            e.to_display_string().as_deref(),
            Some("HKCU\\Run\\Updater")
        );
    }

    #[test]
    fn process_command_string_parses_quoted_command() {
        assert_eq!(
            StartupEntryBase::process_command_string(Some("\"C:\\Program Files\\App\\app.exe\" --bg")),
            Some("C:\\Program Files\\App\\app.exe".to_string())
        );
        assert_eq!(StartupEntryBase::process_command_string(Some("")), None);
        assert_eq!(StartupEntryBase::process_command_string(None), None);
    }

    #[test]
    fn long_string_includes_parent_only_for_normal_entries() {
        let mut e = StartupEntryBase::default();
        e.program_name = Some("P".into());
        e.parent_long_name = Some("HKCU\\Run".into());
        e.command = Some("cmd".into());
        assert_eq!(e.to_long_string(), "P |  | HKCU\\Run | cmd");
        e.kind = StartupKind::Service;
        assert_eq!(e.to_long_string(), "P |  | cmd");
    }
}
