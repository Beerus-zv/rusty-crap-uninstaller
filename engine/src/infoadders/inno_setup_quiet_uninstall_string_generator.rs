//! Port of `InnoSetupQuietUninstallStringGenerator.cs`.

use app_model::config::UninstallToolsGlobalConfig;
use app_model::entry::ApplicationUninstallerEntry;
use app_model::uninstaller_type::UninstallerType;

use super::{IMissingInfoAdder, InfoAdderPriority};

pub struct InnoSetupQuietUninstallStringGenerator;

impl IMissingInfoAdder for InnoSetupQuietUninstallStringGenerator {
    fn add_missing_information(&self, target: &mut ApplicationUninstallerEntry) {
        if target.uninstaller_kind != UninstallerType::InnoSetup {
            return;
        }
        let Some(full) = target.uninstaller_full_filename().filter(|v| !v.is_empty()) else {
            return;
        };
        if !UninstallToolsGlobalConfig::quiet_automatization() {
            return;
        }
        target.quiet_uninstall_string = Some(format!(
            "\"{full}\" /VERYSILENT /SUPPRESSMSGBOXES /NORESTART"
        ));
    }

    fn required_value_names(&self) -> &'static [&'static str] {
        &["UninstallerFullFilename", "UninstallerKind"]
    }
    fn requires_all_values(&self) -> bool {
        true
    }
    fn always_run(&self) -> bool {
        true
    }
    fn can_produce_value_names(&self) -> &'static [&'static str] {
        &["QuietUninstallString"]
    }
    fn priority(&self) -> InfoAdderPriority {
        InfoAdderPriority::Normal
    }
}
