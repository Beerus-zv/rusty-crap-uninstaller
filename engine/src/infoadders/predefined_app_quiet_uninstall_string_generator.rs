//! Port of `PredefinedAppQuietUninstallStringGenerator.cs`.

use app_model::entry::ApplicationUninstallerEntry;

use super::{IMissingInfoAdder, InfoAdderPriority};

pub struct PredefinedAppQuietUninstallStringGenerator;

impl IMissingInfoAdder for PredefinedAppQuietUninstallStringGenerator {
    fn add_missing_information(&self, target: &mut ApplicationUninstallerEntry) {
        if target.quiet_uninstall_possible() || !target.uninstall_possible() {
            return;
        }

        let uninstall_string = target.uninstall_string().to_string();
        if uninstall_string.contains("--msedge-beta") && uninstall_string.contains("--uninstall") {
            target.quiet_uninstall_string = Some(uninstall_string.replace("--uninstall", "--force-uninstall"));
        }
    }

    fn required_value_names(&self) -> &'static [&'static str] {
        &["UninstallString"]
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
