//! Port of `UninstallTools/Factory/DirectoryFactory.cs`.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use app_model::config::UninstallToolsGlobalConfig;
use app_model::entry::ApplicationUninstallerEntry;
use app_model::localisation;
use app_model::progress::{ListGenerationCallback, ListGenerationProgress};
use kloc_tools::extensions::string_ext::{self, Comparison};
use kloc_tools::tools::path_tools;
use kloc_tools::tools::process_tools;
use kloc_tools::tools::windows_tools;

use super::factory_threaded_helpers::drive_application_scan;
use super::i_uninstaller_factory::IUninstallerFactory;
use crate::infoadders::app_executables_searcher::{
    binary_directory_names, scan_directory, sort_list_executables,
};
use crate::infoadders::executable_attribute_extractor::fill_information_from_file_attribs;
use crate::infoadders::util::local_creation_time;

/// Directories on drive roots that commonly hold user applications when
/// `AutoDetectCustomProgramFiles` is on.
const GOOD_DIRECTORY_NAMES: &[&str] = &[
    "Apps",
    "App",
    "Applications",
    "Programs",
    "Games",
    "Game",
    "Portable",
    "PortableApplications",
    "PortablePrograms",
    "PortableGames",
    "PortableApps",
    "LiberKey",
];

const DRIVE_REMOVABLE: u32 = 2;
const DRIVE_FIXED: u32 = 3;

/// `DirectoryInfo.FullName`: the enumerated filesystem path with its real
/// on-disk casing (paths built from `GetDirectories` keep the parent casing
/// they were constructed with and the child name as returned by the disk).
fn full_name(directory: &Path) -> String {
    directory.to_string_lossy().into_owned()
}

fn directory_name(directory: &Path) -> String {
    directory
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn directory_parent(directory: &Path) -> Option<PathBuf> {
    directory.parent().map(Path::to_path_buf)
}

/// `DriveInfo.GetDrives()` type filter result: root path and drive type.
fn get_logical_drives() -> Vec<(String, u32)> {
    #[cfg(windows)]
    {
        use windows::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};
        let mask = unsafe { GetLogicalDrives() };
        let mut out = Vec::new();
        for letter in b'A'..=b'Z' {
            let bit = 1u32 << (letter - b'A');
            if mask & bit == 0 {
                continue;
            }
            let root = format!("{}:\\", letter as char);
            let wide: Vec<u16> = root.encode_utf16().chain(std::iter::once(0)).collect();
            // SAFETY: NUL-terminated root path.
            let drive_type = unsafe { GetDriveTypeW(windows::core::PCWSTR(wide.as_ptr())) };
            out.push((root, drive_type));
        }
        out
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

/// `DirectoryFactory`.
pub struct DirectoryFactory {
    existing_uninstaller_entries: Vec<ApplicationUninstallerEntry>,
}

impl DirectoryFactory {
    pub fn new(existing: Vec<ApplicationUninstallerEntry>) -> Self {
        Self {
            existing_uninstaller_entries: existing,
        }
    }

    pub(crate) fn get_directories_to_skip(
        existing_uninstallers: &[ApplicationUninstallerEntry],
        pf_directories: &[String],
    ) -> Vec<String> {
        let mut dirs: Vec<String> = Vec::new();
        for x in existing_uninstallers {
            if let Some(loc) = x.install_location() {
                dirs.push(loc.to_string());
            }
            if let Some(loc) = x.uninstaller_location() {
                dirs.push(loc.to_string());
            }
            let Some(icon) = x.display_icon() else {
                continue;
            };
            if icon.is_empty() {
                continue;
            }
            let icon_filename = if icon.contains('.') {
                match process_tools::separate_args_from_command(icon) {
                    Ok(cmd) => cmd.file_name,
                    Err(_) => continue,
                }
            } else {
                icon.to_string()
            };
            dirs.push(path_tools::get_directory(&icon_filename));
        }

        let mut seen: HashSet<String> = HashSet::new();
        dirs.into_iter()
            .filter(|x| !x.is_empty())
            .filter(|x| seen.insert(x.clone()))
            .filter(|x| {
                !pf_directories
                    .iter()
                    .any(|pfd| pfd.to_lowercase().contains(&x.to_lowercase()))
            })
            .collect()
    }

    pub(crate) fn find_extra_pf_directories(
        existing_uninstallers: &[ApplicationUninstallerEntry],
    ) -> Vec<PathBuf> {
        let mut groups: Vec<(String, usize)> = Vec::new();
        for x in existing_uninstallers {
            let Some(loc) = x.install_location() else {
                continue;
            };
            if loc.is_empty() {
                continue;
            }
            let parent = match Path::new(loc).parent() {
                Some(p) if !p.as_os_str().is_empty() => p.to_string_lossy().into_owned(),
                _ => continue,
            };
            let key = parent.to_lowercase();
            if let Some(group) = groups.iter_mut().find(|(k, _)| *k == key) {
                group.1 += 1;
            } else {
                groups.push((key, 1));
            }
        }
        groups
            .into_iter()
            .filter(|(_, count)| *count >= 2)
            .filter_map(|(key, _)| {
                let normalized = path_tools::path_to_normal_case(&key);
                let trimmed = normalized.trim_end_matches('\\');
                if trimmed.is_empty() {
                    return None;
                }
                let info = PathBuf::from(trimmed);
                if info.is_dir() { Some(info) } else { None }
            })
            .collect()
    }

    pub(crate) fn get_directories_to_scan(
        existing_uninstallers: &[ApplicationUninstallerEntry],
        pf_directories: &[String],
        dirs_to_skip: &[String],
    ) -> Vec<PathBuf> {
        let mut pf_dirs: Vec<PathBuf> = pf_directories.iter().map(PathBuf::from).collect();

        if UninstallToolsGlobalConfig::auto_detect_custom_program_files() {
            let extras: Vec<PathBuf> = Self::find_extra_pf_directories(existing_uninstallers)
                .into_iter()
                .filter(|d| {
                    !d.to_string_lossy()
                        .to_lowercase()
                        .contains("\\common files")
                })
                .filter(|d| {
                    pf_dirs
                        .iter()
                        .all(|pf| !path_tools::paths_equal(&pf.to_string_lossy(), &d.to_string_lossy()))
                })
                .collect();
            pf_dirs.extend(extras);

            for (root, drive_type) in get_logical_drives() {
                let scan = drive_type == DRIVE_FIXED
                    || (drive_type == DRIVE_REMOVABLE
                        && UninstallToolsGlobalConfig::auto_detect_scan_removable());
                if !scan {
                    continue;
                }
                if let Ok(entries) = std::fs::read_dir(&root) {
                    for entry in entries.flatten() {
                        let path = entry.path();
                        if !path.is_dir() {
                            continue;
                        }
                        let name = directory_name(&path);
                        if GOOD_DIRECTORY_NAMES
                            .iter()
                            .any(|g| g.eq_ignore_ascii_case(&name))
                        {
                            pf_dirs.push(path);
                        }
                    }
                }
            }
        }

        let mut directories_to_check: Vec<PathBuf> = Vec::new();
        for pf in &pf_dirs {
            match std::fs::read_dir(pf) {
                Ok(entries) => {
                    for entry in entries.flatten() {
                        let path = entry.path();
                        if path.is_dir() {
                            directories_to_check.push(path);
                        }
                    }
                }
                Err(_) => continue,
            }
        }

        let mut result: Vec<PathBuf> = Vec::new();
        for check in directories_to_check {
            let full = full_name(&check);
            if dirs_to_skip.iter().any(|skip| {
                full.to_lowercase()
                    .starts_with(&skip.to_lowercase())
            }) {
                continue;
            }
            if result
                .iter()
                .any(|existing| path_tools::paths_equal(&existing.to_string_lossy(), &check.to_string_lossy()))
            {
                continue;
            }
            result.push(check);
        }
        result
    }

    fn create_from_directory_helper(
        results: &mut Vec<ApplicationUninstallerEntry>,
        directory: &Path,
        level: i32,
        dirs_to_skip: &[String],
    ) {
        let dir_full = full_name(directory);
        if level > 2
            || dirs_to_skip
                .iter()
                .any(|x| dir_full.to_lowercase().contains(&x.to_lowercase()))
        {
            return;
        }

        let Ok(scan) = scan_directory(directory) else {
            return;
        };

        if scan.executable_files.len() > 40 {
            return;
        }

        let any_files = !scan.executable_files.is_empty();
        if UninstallToolsGlobalConfig::is_known_folder(&dir_full)
            || (!any_files && scan.bin_subdirs.is_empty())
        {
            for sub in &scan.other_subdirs {
                Self::create_from_directory_helper(results, Path::new(sub), level + 1, dirs_to_skip);
            }
        } else if any_files {
            let mut entry = ApplicationUninstallerEntry::new();

            let name = directory_name(directory);
            let names = binary_directory_names();
            let is_bin_dir = level > 0
                && string_ext::starts_with_any(
                    &name,
                    &names.iter().map(String::as_str).collect::<Vec<_>>(),
                    Comparison::OrdinalIgnoreCase,
                );
            if is_bin_dir {
                if let Some(parent) = directory_parent(directory) {
                    let full = full_name(&parent);
                    let parent_name = directory_name(&parent);
                    entry.set_install_location(Some(&full));
                    entry.set_raw_display_name(Some(&parent_name));
                }
            } else {
                entry.set_install_location(Some(&dir_full));
                entry.set_raw_display_name(Some(&name));
                if level > 0 {
                    if let Some(parent) = directory_parent(directory) {
                        entry.publisher = Some(directory_name(&parent));
                    }
                }
            }

            let display_name_trimmed = entry.display_name_trimmed();
            let sorted = sort_list_executables(scan.executable_files.clone(), &display_name_trimmed);
            if sorted.is_empty() {
                return;
            }
            entry.sorted_executables = Some(sorted.clone());

            if let Some(created) = local_creation_time(&dir_full) {
                entry.install_date = created;
            }

            let best = sorted[0].clone();
            fill_information_from_file_attribs(&mut entry, &best, false);

            results.push(entry);
        }
    }

    /// `TryCreateFromDirectory(DirectoryInfo, ICollection<string>)`.
    pub(crate) fn try_create_from_directory_with_skip(
        directory: &Path,
        dirs_to_skip: &[String],
    ) -> Vec<ApplicationUninstallerEntry> {
        let mut results = Vec::new();
        Self::create_from_directory_helper(&mut results, directory, 0, dirs_to_skip);
        let directory_full = full_name(directory);
        for temp_entry in &mut results {
            if temp_entry.is64_bit == kloc_tools::tools::machine_type::MachineType::Unknown {
                temp_entry.is64_bit =
                    UninstallToolsGlobalConfig::is_path_inside_program_files(&directory_full);
            }
            temp_entry.is_registered = false;
            temp_entry.is_orphaned = true;
        }
        results
    }

    /// `TryCreateFromDirectory(DirectoryInfo, IEnumerable<ApplicationUninstallerEntry>)`.
    pub fn try_create_from_directory(
        directory_to_scan: &Path,
        existing_uninstallers: &[ApplicationUninstallerEntry],
    ) -> Vec<ApplicationUninstallerEntry> {
        let pf_dirs = UninstallToolsGlobalConfig::get_program_files_directories(true);
        let dirs_to_skip = Self::get_directories_to_skip(existing_uninstallers, &pf_dirs);
        let dir_str = full_name(directory_to_scan);
        let name = directory_name(directory_to_scan);
        if UninstallToolsGlobalConfig::is_system_directory(&dir_str)
            || name.to_lowercase().starts_with("windows")
        {
            return Vec::new();
        }
        Self::try_create_from_directory_with_skip(directory_to_scan, &dirs_to_skip)
    }
}

impl IUninstallerFactory for DirectoryFactory {
    fn get_uninstaller_entries(
        &self,
        progress_callback: Option<&ListGenerationCallback>,
    ) -> Vec<ApplicationUninstallerEntry> {
        if let Some(cb) = progress_callback {
            let _ = cb(&ListGenerationProgress::new(
                0,
                -1,
                localisation::PROGRESS_DRIVE_SCAN_GATHERING,
            ));
        }
        let pf_dirs = UninstallToolsGlobalConfig::get_program_files_directories(true);
        let dirs_to_skip = Self::get_directories_to_skip(&self.existing_uninstaller_entries, &pf_dirs);
        let items_to_scan: Vec<String> = Self::get_directories_to_scan(
            &self.existing_uninstaller_entries,
            &pf_dirs,
            &dirs_to_skip,
        )
        .iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
        drive_application_scan(progress_callback, &dirs_to_skip, &items_to_scan)
    }
}

// Keep the windows_tools import referenced on non-Windows builds where the
// drive helper is compiled out.
#[allow(dead_code)]
fn _unused() {
    let _ = windows_tools::WINDOWS7;
    let _ = Arc::new(());
}
