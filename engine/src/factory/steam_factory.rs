//! Port of `UninstallTools/Factory/SteamFactory.cs`.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use app_model::config::UninstallToolsGlobalConfig;
use app_model::entry::ApplicationUninstallerEntry;
use app_model::junk::confidence::ConfidenceRecords;
use app_model::junk::IJunkCreator;
use app_model::junk::containers::{FileSystemJunk, FsJunkPath, IJunkResult};
use app_model::localisation;
use app_model::progress::ListGenerationCallback;
use app_model::uninstaller_type::UninstallerType;
use kloc_tools::io::file_size::FileSize;
use kloc_tools::tools::windows_tools;

use super::factory_tools::{extract_app_data_sets_from_helper_output, start_helper_and_read_output};
use super::i_uninstaller_factory::{IIndependantUninstallerFactory, IUninstallerFactory};
use crate::infoadders::util::local_creation_time;

/// Subfolders inside each Steam library that hold per-app cache data.
const TEMP_FOLDER_NAMES: &[&str] = &["downloading", "shadercache", "temp"];

#[derive(Debug)]
pub struct SteamFactory;

impl SteamFactory {
    pub(crate) fn helper_path() -> String {
        Path::new(UninstallToolsGlobalConfig::assembly_location())
            .join("RcuSteamHelper.exe")
            .to_string_lossy()
            .into_owned()
    }

    /// `SteamFactory.GetSteamInfo` returns the Steam install location, or
    /// `None` when Steam is not installed.
    fn get_steam_info(helper_path: &str) -> Option<String> {
        let output = start_helper_and_read_output(helper_path, "steam")?;
        if output.is_empty() || output.to_lowercase().contains("error") {
            return None;
        }
        let trimmed = output.trim().trim_end_matches(|c| c == '\\' || c == '/');
        if Path::new(trimmed).is_dir() {
            Some(trimmed.to_string())
        } else {
            None
        }
    }

    /// Junk found through `GetJunkResults`, exposed so `SteamFactory` can be
    /// held as `Arc<dyn IJunkCreator>`.
    pub(crate) fn get_junk_results(
        self: &Arc<Self>,
        target: &Arc<ApplicationUninstallerEntry>,
    ) -> Vec<Arc<dyn IJunkResult>> {
        let mut results: Vec<Arc<dyn IJunkResult>> = Vec::new();
        if target.uninstaller_kind != UninstallerType::Steam {
            return results;
        }
        let Some(install_location) = target.install_location() else {
            return results;
        };
        if install_location.is_empty() {
            return results;
        }
        let dir = Path::new(install_location);
        if !dir.is_dir() {
            return results;
        }
        let Some(parent) = dir.parent() else {
            return results;
        };
        if !parent
            .file_name()
            .map(|n| n.to_string_lossy() == "common")
            .unwrap_or(false)
        {
            return results;
        }
        let Some(library_dir) = parent.parent() else {
            return results;
        };
        let rating = target.rating_id().unwrap_or_default();
        let Some(app_id_str) = rating.strip_prefix("Steam App ") else {
            return results;
        };

        let _ = library_dir;
        for cache in TEMP_FOLDER_NAMES {
            let subpath = PathBuf::from(library_dir).join(cache).join(app_id_str);
            if subpath.exists() {
                let creator: Arc<dyn IJunkCreator> = Arc::new(SteamFactoryHandle(Arc::new(SteamFactory)));
                let junk = FileSystemJunk::new(
                    FsJunkPath::Directory(subpath.to_string_lossy().into_owned()),
                    Some(target.clone()),
                    creator,
                );
                junk.base.confidence.add_record(ConfidenceRecords::EXPLICIT_CONNECTION);
                junk.base.confidence.add(4);
                results.push(Arc::new(junk));
            }
        }
        results
    }
}

/// `Arc<SteamFactory>` wrapper used by the junk manager to obtain the Steam
/// junk results (only `kind == Steam` entries with a valid library location).
/// The wrapper carries the `Arc` so each created `FileSystemJunk` can store
/// the factory as its creator, mirroring C# passing `this`.
#[derive(Debug)]
pub struct SteamFactoryHandle(pub Arc<SteamFactory>);

impl IJunkCreator for SteamFactoryHandle {
    fn category_name(&self) -> String {
        localisation::UNINSTALLER_TYPE_STEAM.to_string()
    }

    fn find_junk(&self, target: &Arc<ApplicationUninstallerEntry>) -> Vec<Arc<dyn IJunkResult>> {
        self.0.get_junk_results(target)
    }

    fn setup(&self, _all_uninstallers: &[ApplicationUninstallerEntry]) {}
}

impl IUninstallerFactory for SteamFactory {
    fn get_uninstaller_entries(
        &self,
        _progress_callback: Option<&ListGenerationCallback>,
    ) -> Vec<ApplicationUninstallerEntry> {
        let mut results: Vec<ApplicationUninstallerEntry> = Vec::new();
        let helper_path = Self::helper_path();

        let steam_location = match Self::get_steam_info(&helper_path) {
            Some(loc) => loc,
            None => return results,
        };

        let output = match start_helper_and_read_output(&helper_path, "l /i") {
            Some(o) if !o.is_empty() => o,
            _ => return results,
        };

        for data in extract_app_data_sets_from_helper_output(&output) {
            let app_id = match data.get("AppId").and_then(|s| s.parse::<i32>().ok()) {
                Some(id) => id,
                None => continue,
            };

            let mut entry = ApplicationUninstallerEntry::new();
            entry.set_raw_display_name(data.get("Name").map(String::as_str));
            if let Some(s) = data.get("UninstallString") {
                entry.set_uninstall_string(Some(s));
            }
            if let Some(s) = data.get("InstallDirectory") {
                entry.set_install_location(Some(s));
            }
            entry.uninstaller_kind = UninstallerType::Steam;
            entry.is_valid = true;
            entry.is_orphaned = true;
            entry.set_rating_id(Some(&format!("Steam App {}", app_id)));
            if let Some(size) = data.get("SizeOnDisk").and_then(|s| s.parse::<i64>().ok()) {
                entry.estimated_size = FileSize::from_bytes(size);
            }
            results.push(entry);
        }

        let mut steam_entry = ApplicationUninstallerEntry::new();
        steam_entry.about_url = Some("http://steampowered.com/".to_string());
        steam_entry.set_install_location(Some(&steam_location));
        let steam_exe = Path::new(&steam_location)
            .join("Steam.exe")
            .to_string_lossy()
            .into_owned();
        steam_entry.set_display_icon(Some(&steam_exe));
        steam_entry.set_raw_display_name(Some("Steam"));
        steam_entry.uninstaller_kind = UninstallerType::Nsis;
        let uninstall_exe = Path::new(&steam_location)
            .join("uninstall.exe")
            .to_string_lossy()
            .into_owned();
        steam_entry.set_uninstall_string(Some(&uninstall_exe));
        steam_entry.is_orphaned = false;
        steam_entry.set_rating_id(Some("Steam"));
        steam_entry.is_valid = Path::new(&uninstall_exe).is_file();
        if let Some(created) = local_creation_time(&steam_location) {
            steam_entry.install_date = created;
        }
        steam_entry.publisher = Some("Valve Corporation".to_string());
        steam_entry.estimated_size = FileSize::from_kilobytes(1024 * 700);
        results.push(steam_entry);

        let _ = windows_tools::WINDOWS7;
        results
    }
}

impl IIndependantUninstallerFactory for SteamFactory {
    fn is_enabled(&self) -> bool {
        UninstallToolsGlobalConfig::scan_steam()
    }

    fn display_name(&self) -> String {
        localisation::PROGRESS_APP_STORES_STEAM.to_string()
    }
}
