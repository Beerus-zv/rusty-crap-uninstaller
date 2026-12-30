//! Port of `UninstallTools/Factory/OculusFactory.cs`.

use std::path::Path;

use app_model::config::UninstallToolsGlobalConfig;
use app_model::entry::ApplicationUninstallerEntry;
use app_model::localisation;
use app_model::progress::ListGenerationCallback;
use app_model::uninstaller_type::UninstallerType;
use kloc_tools::extensions::string_ext;

use super::application_entry_tools::cleanup_display_version;
use super::factory_tools::{extract_app_data_sets_from_helper_output, start_helper_and_read_output};
use super::i_uninstaller_factory::{IIndependantUninstallerFactory, IUninstallerFactory};
use crate::infoadders::executable_attribute_extractor::fill_information_from_file_attribs;

pub struct OculusFactory;

impl OculusFactory {
    pub(crate) fn helper_path() -> String {
        Path::new(UninstallToolsGlobalConfig::assembly_location())
            .join("RcuOculusHelper.exe")
            .to_string_lossy()
            .into_owned()
    }

    #[allow(dead_code)]
    pub(crate) fn is_helper_available() -> bool {
        Path::new(&Self::helper_path()).is_file()
    }
}

impl IUninstallerFactory for OculusFactory {
    fn get_uninstaller_entries(
        &self,
        _progress_callback: Option<&ListGenerationCallback>,
    ) -> Vec<ApplicationUninstallerEntry> {
        let mut results: Vec<ApplicationUninstallerEntry> = Vec::new();

        let helper_path = Self::helper_path();
        let output = match start_helper_and_read_output(&helper_path, "/query") {
            Some(o) if !o.is_empty() => o,
            _ => return results,
        };

        let datasets = extract_app_data_sets_from_helper_output(&output);
        for data in datasets {
            let name = match data.get("CanonicalName") {
                Some(n) if !n.is_empty() => n.clone(),
                _ => continue,
            };

            let uninstall_str = format!("\"{helper_path}\" /uninstall {name}");

            let mut entry = ApplicationUninstallerEntry::new();
            entry.set_rating_id(Some(&name));
            entry.set_uninstall_string(Some(&uninstall_str));
            entry.quiet_uninstall_string = Some(uninstall_str);
            entry.is_valid = true;
            entry.uninstaller_kind = UninstallerType::Oculus;

            if let Some(loc) = data.get("InstallLocation") {
                entry.set_install_location(Some(loc));
            }
            if let Some(ver) = data.get("Version") {
                entry.display_version = cleanup_display_version(Some(ver.as_str()));
            }
            entry.is_protected = data
                .get("IsCore")
                .map(|v| v.eq_ignore_ascii_case("true"))
                .unwrap_or(false);

            if let Some(exe) = data.get("LaunchFile") {
                if Path::new(exe).is_file() {
                    fill_information_from_file_attribs(&mut entry, exe, true);
                    entry.set_display_icon(Some(exe));
                }
            }
            if let Some(loc) = data.get("InstallLocation") {
                if Path::new(loc).is_dir() {
                    if let Some(created) = crate::infoadders::util::local_creation_time(loc) {
                        entry.install_date = created;
                    }
                }
            }
            let raw = entry.raw_display_name().unwrap_or("").to_string();
            if raw.is_empty() {
                let titled = name.replace('-', " ");
                entry.set_raw_display_name(Some(&string_ext::to_title_case(&titled)));
            }
            results.push(entry);
        }

        results
    }
}

impl IIndependantUninstallerFactory for OculusFactory {
    fn is_enabled(&self) -> bool {
        UninstallToolsGlobalConfig::scan_oculus()
    }

    fn display_name(&self) -> String {
        localisation::PROGRESS_APP_STORES_OCULUS.to_string()
    }
}
