//! Port of `UninstallTools/Factory/ScriptFactory.cs`.

use std::path::Path;

use app_model::config::UninstallToolsGlobalConfig;
use app_model::entry::ApplicationUninstallerEntry;
use app_model::localisation;
use app_model::progress::ListGenerationCallback;

use super::factory_tools::{extract_app_data_sets_from_helper_output, start_helper_and_read_output};
use super::i_uninstaller_factory::{IIndependantUninstallerFactory, IUninstallerFactory};

pub struct ScriptFactory;

/// Public writable `string` properties of `ApplicationUninstallerEntry`, in
/// declaration order (`typeof(ApplicationUninstallerEntry).GetProperties(...)`
/// filtered to `CanWrite && PropertyType == typeof(string)`).
pub(crate) const ENTRY_STRING_PROPERTIES: &[&str] = &[
    "DisplayName",
    "RawDisplayName",
    "Comment",
    "AboutUrl",
    "DisplayVersion",
    "Publisher",
    "InstallLocation",
    "InstallSource",
    "ModifyPath",
    "DisplayIcon",
    "UninstallString",
    "QuietUninstallString",
    "UninstallerFullFilename",
    "UninstallerLocation",
    "RegistryKeyName",
    "RegistryPath",
    "RatingId",
    "CacheIdOverride",
    "ParentKeyName",
];

fn set_string_property(entry: &mut ApplicationUninstallerEntry, name: &str, value: &str) {
    match name {
        "DisplayName" => entry.set_display_name(Some(value)),
        "RawDisplayName" => entry.set_raw_display_name(Some(value)),
        "Comment" => entry.comment = Some(value.to_string()),
        "AboutUrl" => entry.about_url = Some(value.to_string()),
        "DisplayVersion" => entry.display_version = Some(value.to_string()),
        "Publisher" => entry.publisher = Some(value.to_string()),
        "InstallLocation" => entry.set_install_location(Some(value)),
        "InstallSource" => entry.set_install_source(Some(value)),
        "ModifyPath" => entry.set_modify_path(Some(value)),
        "DisplayIcon" => entry.set_display_icon(Some(value)),
        "UninstallString" => entry.set_uninstall_string(Some(value)),
        "QuietUninstallString" => entry.quiet_uninstall_string = Some(value.to_string()),
        "UninstallerFullFilename" => entry.set_uninstaller_full_filename(Some(value)),
        "UninstallerLocation" => entry.set_uninstaller_location(Some(value)),
        "RegistryKeyName" => entry.registry_key_name = Some(value.to_string()),
        "RegistryPath" => entry.registry_path = Some(value.to_string()),
        "RatingId" => entry.set_rating_id(Some(value)),
        "CacheIdOverride" => entry.cache_id_override = Some(value.to_string()),
        "ParentKeyName" => entry.parent_key_name = Some(value.to_string()),
        _ => {}
    }
}

impl ScriptFactory {
    pub(crate) fn helper_path() -> String {
        Path::new(UninstallToolsGlobalConfig::assembly_location())
            .join("RcuScriptHelper.exe")
            .to_string_lossy()
            .into_owned()
    }
}

impl IUninstallerFactory for ScriptFactory {
    fn get_uninstaller_entries(
        &self,
        _progress_callback: Option<&ListGenerationCallback>,
    ) -> Vec<ApplicationUninstallerEntry> {
        let mut results: Vec<ApplicationUninstallerEntry> = Vec::new();

        if !Path::new(&Self::helper_path()).is_file() {
            return results;
        }
        let output = match start_helper_and_read_output(&Self::helper_path(), "list") {
            Some(o) if !o.is_empty() => o,
            _ => return results,
        };

        let shield = crate::win::icon::try_extract_stock_shield_icon();

        for data in extract_app_data_sets_from_helper_output(&output) {
            let mut entry = ApplicationUninstallerEntry::new();
            for prop in ENTRY_STRING_PROPERTIES {
                if let Some(value) = data.get(*prop) {
                    if !value.is_empty() {
                        set_string_property(&mut entry, prop, value);
                    }
                }
            }
            if !entry.uninstall_possible() && !entry.quiet_uninstall_possible() {
                continue;
            }
            if entry.publisher.as_deref().map(str::is_empty).unwrap_or(true) {
                entry.publisher = Some("Script".to_string());
            }
            if shield.is_some() {
                entry.icon_bitmap = shield.clone();
            }
            results.push(entry);
        }

        results
    }
}

impl IIndependantUninstallerFactory for ScriptFactory {
    fn is_enabled(&self) -> bool {
        UninstallToolsGlobalConfig::scan_pre_defined()
    }

    fn display_name(&self) -> String {
        localisation::PROGRESS_APP_STORES_TEMPLATES.to_string()
    }
}
