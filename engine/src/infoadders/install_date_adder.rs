//! Port of `InstallDateAdder.cs`.

use std::path::Path;

use app_model::date_time::DateTimeValue;
use app_model::entry::ApplicationUninstallerEntry;

use super::util::{local_creation_time, local_last_write_time};
use super::{IMissingInfoAdder, InfoAdderPriority};

pub struct InstallDateAdder;

impl IMissingInfoAdder for InstallDateAdder {
    fn add_missing_information(&self, target: &mut ApplicationUninstallerEntry) {
        let full = target.uninstaller_full_filename().map(str::to_string);
        let loc = target.install_location().map(str::to_string);

        if let Some(full) = full.as_deref().filter(|p| Path::new(p).is_file()) {
            if let Some(time) = local_creation_time(full) {
                target.install_date = time;
                return;
            }
        } else if let Some(loc) = loc.as_deref().filter(|p| Path::new(p).is_dir()) {
            if let Some(time) = local_last_write_time(loc) {
                target.install_date = time;
                return;
            }
        }
        // No branch ran or the metadata call failed; another adder may still
        // produce the date. Explicit failure resets to MinValue like C# catch.
        let _ = DateTimeValue::MIN_VALUE;
    }

    fn required_value_names(&self) -> &'static [&'static str] {
        &["InstallLocation", "UninstallerFullFilename"]
    }
    fn requires_all_values(&self) -> bool {
        false
    }
    fn always_run(&self) -> bool {
        false
    }
    fn can_produce_value_names(&self) -> &'static [&'static str] {
        &["InstallDate"]
    }
    fn priority(&self) -> InfoAdderPriority {
        InfoAdderPriority::RunLast
    }
}
