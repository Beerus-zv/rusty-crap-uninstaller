//! Port of `UninstallTools/Factory/StoreAppFactory.cs`.

use std::path::Path;

use app_model::config::UninstallToolsGlobalConfig;
use app_model::entry::ApplicationUninstallerEntry;
use app_model::localisation;
use app_model::progress::ListGenerationCallback;
use app_model::uninstaller_type::UninstallerType;
use kloc_tools::native::csidl::Csidl;
use kloc_tools::tools::windows_tools;

use super::factory_tools::{extract_app_data_sets_from_helper_output, start_helper_and_read_output};
use super::i_uninstaller_factory::{IIndependantUninstallerFactory, IUninstallerFactory};
use crate::infoadders::util::local_creation_time;

pub struct StoreAppFactory;

impl StoreAppFactory {
    pub(crate) fn helper_path() -> String {
        Path::new(UninstallToolsGlobalConfig::assembly_location())
            .join("RcuStoreAppHelper.exe")
            .to_string_lossy()
            .into_owned()
    }

    /// `StoreAppFactory.GetPowerShellRemoveCommand`.
    pub fn get_power_shell_remove_command(full_name: &str) -> String {
        format!("Remove-AppxPackage -package {full_name} -confirm:$false")
    }

    /// `StoreAppFactory.ToPowerShellRemoveCommands`: `Remove-AppxPackage`
    /// command per entry, `Comment` carries the package full name.
    pub fn to_power_shell_remove_commands(entries: &[ApplicationUninstallerEntry]) -> Vec<String> {
        entries
            .iter()
            .filter(|x| x.uninstaller_kind == UninstallerType::StoreApp)
            .map(|x| Self::get_power_shell_remove_command(x.comment.as_deref().unwrap_or("")))
            .collect()
    }
}

fn parse_convert_bool(value: &str) -> Option<bool> {
    let v = value.trim();
    if v.eq_ignore_ascii_case("true") {
        Some(true)
    } else if v.eq_ignore_ascii_case("false") {
        Some(false)
    } else {
        None
    }
}

impl IUninstallerFactory for StoreAppFactory {
    fn get_uninstaller_entries(
        &self,
        _progress_callback: Option<&ListGenerationCallback>,
    ) -> Vec<ApplicationUninstallerEntry> {
        let mut results: Vec<ApplicationUninstallerEntry> = Vec::new();
        let helper_path = Self::helper_path();
        if !Path::new(&helper_path).is_file() {
            return results;
        }
        let output = match start_helper_and_read_output(&helper_path, "/query") {
            Some(o) if !o.is_empty() => o,
            _ => return results,
        };
        let windows_path = windows_tools::get_environment_path(Csidl::Windows);

        for data in extract_app_data_sets_from_helper_output(&output) {
            let install_location = match data.get("InstalledLocation") {
                Some(loc) if Path::new(loc).is_dir() => loc.clone(),
                _ => continue,
            };
            let full_name = match data.get("FullName") {
                Some(f) if !f.is_empty() => f.clone(),
                _ => continue,
            };
            let uninstall_str = format!("\"{helper_path}\" /uninstall \"{full_name}\"");
            let is_protected = data
                .get("IsProtected")
                .and_then(|v| parse_convert_bool(v))
                .unwrap_or(false);

            let mut entry = ApplicationUninstallerEntry::new();
            entry.comment = Some(full_name.clone());
            entry.cache_id_override = Some(full_name.clone());
            let rating = match full_name.find('_') {
                Some(sep) if sep > 0 => full_name[..sep].to_string(),
                _ => full_name.clone(),
            };
            entry.set_rating_id(Some(&rating));
            entry.set_uninstall_string(Some(&uninstall_str));
            entry.quiet_uninstall_string = Some(uninstall_str);
            let display_name = data
                .get("DisplayName")
                .map(|s| s.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or(full_name.as_str());
            entry.set_raw_display_name(Some(display_name));
            if let Some(publisher) = data.get("PublisherDisplayName") {
                entry.publisher = Some(publisher.clone());
            }
            entry.is_valid = true;
            entry.uninstaller_kind = UninstallerType::StoreApp;
            entry.set_install_location(Some(&install_location));
            if let Some(created) = local_creation_time(&install_location) {
                entry.install_date = created;
            }
            entry.is_protected = is_protected;
            entry.system_component = is_protected;

            if let Some(logo) = data.get("Logo") {
                if Path::new(logo).is_file() {
                    // C# sets both the path and the decoded icon together;
                    // on any exception it clears both.
                    entry.set_display_icon(Some(logo));
                    match crate::win::icon::try_extract_associated_icon(Some(logo)) {
                        Some(icon) => entry.icon_bitmap = Some(icon),
                        None => entry.set_display_icon(None),
                    }
                }
            }
            if !windows_path.is_empty()
                && install_location
                    .to_lowercase()
                    .starts_with(&windows_path.to_lowercase())
            {
                entry.system_component = true;
            }
            results.push(entry);
        }

        results
    }
}

impl IIndependantUninstallerFactory for StoreAppFactory {
    fn is_enabled(&self) -> bool {
        UninstallToolsGlobalConfig::scan_store_apps()
    }

    fn display_name(&self) -> String {
        localisation::PROGRESS_APP_STORES_WIN_STORE.to_string()
    }
}
