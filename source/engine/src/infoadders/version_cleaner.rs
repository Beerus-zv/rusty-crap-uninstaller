//! Port of `VersionCleaner.cs`.

use app_model::entry::ApplicationUninstallerEntry;
use app_model::entry_tools;

use super::{IMissingInfoAdder, InfoAdderPriority};

pub struct VersionCleaner;

impl IMissingInfoAdder for VersionCleaner {
    fn add_missing_information(&self, target: &mut ApplicationUninstallerEntry) {
        let Some(version) = target
            .display_version
            .as_deref()
            .filter(|v| !v.is_empty())
            .map(str::to_string)
        else {
            return;
        };
        target.display_version = entry_tools::cleanup_display_version(Some(&version));
    }

    fn required_value_names(&self) -> &'static [&'static str] {
        &["DisplayVersion"]
    }
    fn requires_all_values(&self) -> bool {
        true
    }
    fn always_run(&self) -> bool {
        true
    }
    fn can_produce_value_names(&self) -> &'static [&'static str] {
        &[]
    }
    fn priority(&self) -> InfoAdderPriority {
        InfoAdderPriority::RunDeadLast
    }
}
