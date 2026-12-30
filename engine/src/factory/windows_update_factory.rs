//! Port of `UninstallTools/Factory/WindowsUpdateFactory.cs`.

use std::path::Path;

use app_model::config::UninstallToolsGlobalConfig;
use app_model::date_time::DateTimeValue;
use app_model::entry::ApplicationUninstallerEntry;
use app_model::localisation;
use app_model::progress::ListGenerationCallback;
use app_model::uninstaller_type::UninstallerType;
use kloc_tools::io::file_size::FileSize;
use kloc_tools::tools::guid_tools;

use super::application_entry_tools::cleanup_display_version;
use super::factory_tools::{extract_app_data_sets_from_helper_output, start_helper_and_read_output};
use super::i_uninstaller_factory::{IIndependantUninstallerFactory, IUninstallerFactory};

pub struct WindowsUpdateFactory;

impl WindowsUpdateFactory {
    pub(crate) fn helper_path() -> String {
        Path::new(UninstallToolsGlobalConfig::assembly_location())
            .join("RcuWinUpdateHelper.exe")
            .to_string_lossy()
            .into_owned()
    }
}

/// Parses `bool.TryParse` (case-insensitive `True` / `False` only).
fn parse_bool(value: &str) -> Option<bool> {
    if value.eq_ignore_ascii_case("true") {
        Some(true)
    } else if value.eq_ignore_ascii_case("false") {
        Some(false)
    } else {
        None
    }
}

fn map_dataset(data: &std::collections::HashMap<String, String>, helper_path: &str) -> Option<ApplicationUninstallerEntry> {
    let mut entry = ApplicationUninstallerEntry::new();
    entry.uninstaller_kind = UninstallerType::WindowsUpdate;
    entry.is_update = true;
    entry.publisher = Some("Microsoft Corporation".to_string());

    let mut rating_set = false;
    for (key, value) in data {
        match key.as_str() {
            "UpdateID" => {
                entry.set_rating_id(Some(value));
                rating_set = true;
                if let Some(guid) = guid_tools::try_extract_guid(value) {
                    entry.bundle_provider_key = guid;
                }
            }
            "RevisionNumber" => {
                entry.display_version = cleanup_display_version(Some(value));
            }
            "Title" => {
                entry.set_raw_display_name(Some(value));
            }
            "IsUninstallable" => {
                if let Some(uninstallable) = parse_bool(value) {
                    entry.is_protected = !uninstallable;
                }
            }
            "SupportUrl" => {
                entry.about_url = Some(value.clone());
            }
            "MinDownloadSize" => {
                if let Ok(size) = value.parse::<i64>() {
                    entry.estimated_size = FileSize::from_bytes(size);
                }
            }
            "MaxDownloadSize" => {}
            "LastDeploymentChangeTime" => {
                if let Some(date) = DateTimeValue::parse(value) {
                    if !date.is_min_value() {
                        entry.install_date = date;
                    }
                }
            }
            _ => {}
        }
    }
    let _ = rating_set;

    let rating_id = entry.rating_id().unwrap_or_default();
    let uninstall_string = format!("\"{helper_path}\" uninstall {rating_id}");
    entry.set_uninstall_string(Some(&uninstall_string));
    entry.quiet_uninstall_string = Some(uninstall_string);
    Some(entry)
}

impl IUninstallerFactory for WindowsUpdateFactory {
    fn get_uninstaller_entries(
        &self,
        _progress_callback: Option<&ListGenerationCallback>,
    ) -> Vec<ApplicationUninstallerEntry> {
        let mut results: Vec<ApplicationUninstallerEntry> = Vec::new();
        let helper_path = Self::helper_path();
        if !Path::new(&helper_path).is_file() {
            return results;
        }
        let output = match start_helper_and_read_output(&helper_path, "list") {
            Some(o) => o,
            None => return results,
        };
        if output.is_empty() || output.trim_start().to_lowercase().starts_with("error") {
            return results;
        }
        for data in extract_app_data_sets_from_helper_output(&output) {
            if let Some(entry) = map_dataset(&data, &helper_path) {
                results.push(entry);
            }
        }
        results
    }
}

impl IIndependantUninstallerFactory for WindowsUpdateFactory {
    fn is_enabled(&self) -> bool {
        UninstallToolsGlobalConfig::scan_win_updates()
    }

    fn display_name(&self) -> String {
        localisation::PROGRESS_APP_STORES_WIN_UPDATES.to_string()
    }
}
