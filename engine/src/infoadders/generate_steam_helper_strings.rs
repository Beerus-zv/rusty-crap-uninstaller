//! Port of `GenerateSteamHelperStrings.cs`.

use app_model::config::UninstallToolsGlobalConfig;
use app_model::entry::ApplicationUninstallerEntry;
use app_model::uninstaller_type::UninstallerType;

use super::{IMissingInfoAdder, InfoAdderPriority};

/// `SteamFactory.SteamHelperPath`.
pub fn steam_helper_path() -> String {
    format!(
        "{}\\RcuSteamHelper.exe",
        UninstallToolsGlobalConfig::assembly_location().trim_end_matches(['\\', '/'])
    )
}

pub struct GenerateSteamHelperStrings;

impl IMissingInfoAdder for GenerateSteamHelperStrings {
    fn add_missing_information(&self, target: &mut ApplicationUninstallerEntry) {
        if target.uninstaller_kind != UninstallerType::Steam {
            return;
        }

        let rating_id = target.rating_id().unwrap_or_default();
        let app_id = match rating_id
            .split(' ')
            .filter(|s| !s.is_empty())
            .last()
        {
            Some(v) => v,
            None => return,
        };
        if app_id.parse::<i32>().is_err() {
            return;
        }

        let helper = steam_helper_path();
        if !target.uninstall_possible() || UninstallToolsGlobalConfig::quiet_automatization() {
            target.set_uninstall_string(Some(&format!("\"{helper}\" uninstall {app_id}")));
        }

        if UninstallToolsGlobalConfig::quiet_automatization() {
            target.quiet_uninstall_string =
                Some(format!("\"{helper}\" uninstall /silent {app_id}"));
        }
    }

    fn required_value_names(&self) -> &'static [&'static str] {
        &["UninstallerKind", "RatingId"]
    }
    fn requires_all_values(&self) -> bool {
        true
    }
    fn always_run(&self) -> bool {
        true
    }
    fn can_produce_value_names(&self) -> &'static [&'static str] {
        &["UninstallString", "QuietUninstallString"]
    }
    fn priority(&self) -> InfoAdderPriority {
        InfoAdderPriority::RunLast
    }
}
