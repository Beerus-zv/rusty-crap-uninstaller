//! Port of `NsisQuietUninstallStringGenerator.cs`.

use app_model::config::UninstallToolsGlobalConfig;
use app_model::entry::ApplicationUninstallerEntry;
use app_model::uninstaller_type::UninstallerType;

use super::{IMissingInfoAdder, InfoAdderPriority};

pub struct NsisQuietUninstallStringGenerator;

impl IMissingInfoAdder for NsisQuietUninstallStringGenerator {
    fn add_missing_information(&self, target: &mut ApplicationUninstallerEntry) {
        if target.quiet_uninstall_possible()
            || target.uninstaller_kind != UninstallerType::Nsis
            || target.uninstall_string_opt().is_none_or(str::is_empty)
        {
            return;
        }
        if !UninstallToolsGlobalConfig::quiet_automatization()
            || !UninstallToolsGlobalConfig::uninstaller_automatizer_exists()
        {
            return;
        }

        let mut nsis_command_start = format!(
            "\"{}\" {} ",
            UninstallToolsGlobalConfig::uninstaller_automatizer_path(),
            UninstallerType::Nsis.as_str()
        );
        if UninstallToolsGlobalConfig::quiet_automatization_kill_stuck() {
            nsis_command_start.push_str("/K ");
        }
        nsis_command_start.push_str(target.uninstall_string_opt().unwrap_or(""));
        target.quiet_uninstall_string = Some(nsis_command_start);
    }

    fn required_value_names(&self) -> &'static [&'static str] {
        &["UninstallString", "UninstallerKind"]
    }
    fn requires_all_values(&self) -> bool {
        true
    }
    fn always_run(&self) -> bool {
        false
    }
    fn can_produce_value_names(&self) -> &'static [&'static str] {
        &["QuietUninstallString"]
    }
    fn priority(&self) -> InfoAdderPriority {
        InfoAdderPriority::Normal
    }
}
