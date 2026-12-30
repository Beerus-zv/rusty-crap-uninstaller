//! Port of `UninstallTools/Uninstaller/*`: uninstall manager, bulk uninstall
//! entry and the bulk uninstall task controller.

pub mod bulk_entry;
pub mod bulk_task;
pub mod manager;
mod process;

use std::fmt;

use app_model::localisation;

pub use bulk_entry::{BulkUninstallEntry, RunUninstallerOptions, SkipCurrentLevel};
pub use bulk_task::BulkUninstallTask;
pub use manager::{
    create_bulk_uninstall_task, get_msi_string, modify, quiet_uninstaller_is_cli, rename,
    run_uninstaller, run_uninstaller_with, uninstall_using_msi,
};
pub use process::SpawnedProcess;

/// `UninstallStatus`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UninstallStatus {
    Uninstalling,
    Waiting,
    Completed,
    Failed,
    Skipped,
    Protected,
    Invalid,
    Paused,
}

impl UninstallStatus {
    /// C# enum member name.
    pub fn enum_name(self) -> &'static str {
        match self {
            UninstallStatus::Uninstalling => "Uninstalling",
            UninstallStatus::Waiting => "Waiting",
            UninstallStatus::Completed => "Completed",
            UninstallStatus::Failed => "Failed",
            UninstallStatus::Skipped => "Skipped",
            UninstallStatus::Protected => "Protected",
            UninstallStatus::Invalid => "Invalid",
            UninstallStatus::Paused => "Paused",
        }
    }

    /// `GetLocalisedName()` from the `[LocalisedName]` attributes.
    pub fn localised_name(self) -> &'static str {
        match self {
            UninstallStatus::Uninstalling => localisation::UNINSTALL_STATUS_UNINSTALLING,
            UninstallStatus::Waiting => localisation::UNINSTALL_STATUS_WAITING,
            UninstallStatus::Completed => localisation::UNINSTALL_STATUS_COMPLETED,
            UninstallStatus::Failed => localisation::UNINSTALL_STATUS_FAILED,
            UninstallStatus::Skipped => localisation::UNINSTALL_STATUS_SKIPPED,
            UninstallStatus::Protected => localisation::UNINSTALL_STATUS_PROTECTED,
            UninstallStatus::Invalid => localisation::UNINSTALL_STATUS_INVALID,
            UninstallStatus::Paused => localisation::UNINSTALL_STATUS_PAUSED,
        }
    }
}

impl fmt::Display for UninstallStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.localised_name())
    }
}

/// `MsiUninstallModes`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MsiUninstallModes {
    InstallModify,
    Uninstall,
    QuietUninstall,
}

/// `BulkUninstallConfiguration`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BulkUninstallConfiguration {
    pub auto_kill_stuck_quiet: bool,
    pub retry_failed_quiet: bool,
    pub ignore_protection: bool,
    pub prefer_quiet: bool,
    pub simulate: bool,
}

impl BulkUninstallConfiguration {
    pub fn new(
        ignore_protection: bool,
        prefer_quiet: bool,
        simulate: bool,
        auto_kill_stuck_quiet: bool,
        retry_failed_quiet: bool,
    ) -> Self {
        Self {
            auto_kill_stuck_quiet,
            retry_failed_quiet,
            ignore_protection,
            prefer_quiet,
            simulate,
        }
    }
}

impl Default for BulkUninstallConfiguration {
    fn default() -> Self {
        Self {
            auto_kill_stuck_quiet: false,
            retry_failed_quiet: false,
            ignore_protection: false,
            prefer_quiet: false,
            simulate: false,
        }
    }
}

/// Errors surfaced by the uninstall manager (the C# exception taxonomy:
/// `NoWayToUninstallException`, `IOException`, `FormatException`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UninstallError {
    NoWayToUninstall,
    Io(String),
    Format(String),
    /// `OperationCanceledException` used by `BulkUninstallEntry.CurrentError`.
    Cancelled(String),
    Other(String),
}

impl UninstallError {
    /// `Exception.Message` equivalent.
    pub fn message(&self) -> &str {
        match self {
            UninstallError::NoWayToUninstall => localisation::UNINSTALL_ERROR_NOWAYTOUNINSTALL,
            UninstallError::Io(m)
            | UninstallError::Format(m)
            | UninstallError::Cancelled(m)
            | UninstallError::Other(m) => m,
        }
    }
}

impl fmt::Display for UninstallError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.message())
    }
}

impl std::error::Error for UninstallError {}
