//! Port of `Is64BitGetter.cs`.

use std::path::Path;

use app_model::entry::ApplicationUninstallerEntry;
use kloc_tools::tools::filesystem_tools;
use kloc_tools::tools::machine_type::MachineType;

use super::{IMissingInfoAdder, InfoAdderPriority};

pub struct Is64BitGetter;

impl IMissingInfoAdder for Is64BitGetter {
    fn add_missing_information(&self, target: &mut ApplicationUninstallerEntry) {
        let Some(sorted) = &target.sorted_executables else {
            return;
        };
        if sorted.is_empty() || target.is64_bit != MachineType::Unknown {
            return;
        }
        target.is64_bit = filesystem_tools::check_executable_machine_type(Path::new(&sorted[0]))
            .unwrap_or(MachineType::Unknown);
    }

    fn required_value_names(&self) -> &'static [&'static str] {
        &["SortedExecutables"]
    }
    fn requires_all_values(&self) -> bool {
        true
    }
    fn always_run(&self) -> bool {
        false
    }
    fn can_produce_value_names(&self) -> &'static [&'static str] {
        &["Is64Bit"]
    }
    fn priority(&self) -> InfoAdderPriority {
        InfoAdderPriority::Normal
    }
}
