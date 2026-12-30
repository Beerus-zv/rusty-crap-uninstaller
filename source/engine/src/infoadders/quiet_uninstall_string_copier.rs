//! Port of `QuietUninstallStringCopier.cs`.

use app_model::entry::ApplicationUninstallerEntry;

use super::{IMissingInfoAdder, InfoAdderPriority};

pub struct QuietUninstallStringCopier;

impl IMissingInfoAdder for QuietUninstallStringCopier {
    fn add_missing_information(&self, target: &mut ApplicationUninstallerEntry) {
        let quiet = target.quiet_uninstall_string.clone();
        target.set_uninstall_string(quiet.as_deref());
    }

    fn required_value_names(&self) -> &'static [&'static str] {
        &["QuietUninstallString"]
    }
    fn requires_all_values(&self) -> bool {
        true
    }
    fn always_run(&self) -> bool {
        false
    }
    fn can_produce_value_names(&self) -> &'static [&'static str] {
        &["UninstallString"]
    }
    fn priority(&self) -> InfoAdderPriority {
        InfoAdderPriority::RunFirst
    }
}
