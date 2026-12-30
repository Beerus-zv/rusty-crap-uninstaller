//! Port of `InstallLocationGenerator.cs`.

use app_model::entry::ApplicationUninstallerEntry;
use app_model::uninstaller_type::UninstallerType;

use super::{IMissingInfoAdder, InfoAdderPriority};

pub struct InstallLocationGenerator;

impl IMissingInfoAdder for InstallLocationGenerator {
    fn add_missing_information(&self, target: &mut ApplicationUninstallerEntry) {
        if matches!(
            target.uninstaller_kind,
            UninstallerType::Nsis | UninstallerType::InnoSetup
        ) {
            if let Some(loc) = target
                .uninstaller_location()
                .filter(|v| !v.is_empty())
                .map(str::to_string)
            {
                target.set_install_location(Some(&loc));
            }
        }
    }

    fn required_value_names(&self) -> &'static [&'static str] {
        &["UninstallerKind", "UninstallerLocation"]
    }
    fn requires_all_values(&self) -> bool {
        true
    }
    fn always_run(&self) -> bool {
        false
    }
    fn can_produce_value_names(&self) -> &'static [&'static str] {
        &["InstallLocation"]
    }
    fn priority(&self) -> InfoAdderPriority {
        InfoAdderPriority::RunFirst
    }
}
