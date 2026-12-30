//! Port of `MsiInfoAdder.cs`.

use std::collections::HashMap;
use std::path::Path;

use app_model::config::UninstallToolsGlobalConfig;
use app_model::date_time::DateTimeValue;
use app_model::entry::ApplicationUninstallerEntry;
use app_model::entry_tools;
use app_model::uninstaller_type::UninstallerType;
use kloc_tools::io::msi_tools;
use kloc_tools::native::msi_wrapper::install_property as ip;
use kloc_tools::tools::guid_tools::GuidBytes;
use kloc_tools::tools::machine_type::MachineType;

use super::app_executables_searcher::{scan_directory, sort_list_executables};
use super::util::{full_path, get_directory_name, has_extension};
use super::{IMissingInfoAdder, InfoAdderPriority};

pub struct MsiInfoAdder;

impl IMissingInfoAdder for MsiInfoAdder {
    fn add_missing_information(&self, target: &mut ApplicationUninstallerEntry) {
        if target.uninstaller_kind != UninstallerType::Msiexec {
            return;
        }
        let guid = target.bundle_provider_key;
        apply_msi_info(target, &guid);
    }

    fn required_value_names(&self) -> &'static [&'static str] {
        &["UninstallerKind", "BundleProviderKey"]
    }
    fn requires_all_values(&self) -> bool {
        true
    }
    fn always_run(&self) -> bool {
        false
    }
    fn can_produce_value_names(&self) -> &'static [&'static str] {
        &[
            "RawDisplayName",
            "DisplayVersion",
            "Publisher",
            "InstallLocation",
            "InstallSource",
            "UninstallerFullFilename",
            "DisplayIcon",
            "AboutUrl",
            "InstallDate",
        ]
    }
    fn priority(&self) -> InfoAdderPriority {
        InfoAdderPriority::RunFirst
    }
}

fn get_msi(guid: &GuidBytes, property: &str) -> String {
    msi_tools::msi_get_product_info(guid, property).unwrap_or_default()
}

fn fill_in_missing_msi_helper(
    entry: &mut ApplicationUninstallerEntry,
    get: impl Fn(&ApplicationUninstallerEntry) -> Option<String>,
    set: impl Fn(&mut ApplicationUninstallerEntry, String),
    guid: &GuidBytes,
    properties: &[&str],
) {
    if get(entry).is_none_or(|v| v.is_empty()) {
        for &item in properties {
            let temp = get_msi(guid, item);
            if !temp.is_empty() {
                set(entry, temp);
            }
        }
    }
}

/// `ApplyMsiInfo(entry, guid)`.
pub fn apply_msi_info(entry: &mut ApplicationUninstallerEntry, guid: &GuidBytes) {
    if !msi_tools::is_installed(guid) {
        return;
    }

    fill_in_missing_msi_helper(
        entry,
        |e| e.raw_display_name().map(str::to_string),
        |e, x| e.set_raw_display_name(Some(&x)),
        guid,
        &[ip::INSTALLEDPRODUCTNAME, ip::PRODUCTNAME],
    );

    fill_in_missing_msi_helper(
        entry,
        |e| e.display_version.clone(),
        |e, x| e.display_version = entry_tools::cleanup_display_version(Some(&x)),
        guid,
        &[ip::VERSIONSTRING, ip::VERSION],
    );

    fill_in_missing_msi_helper(
        entry,
        |e| e.publisher.clone(),
        |e, x| e.publisher = Some(x),
        guid,
        &[ip::PUBLISHER],
    );

    fill_in_missing_msi_helper(
        entry,
        |e| e.install_location().map(str::to_string),
        |e, x| e.set_install_location(Some(x.as_str())),
        guid,
        &[ip::INSTALLLOCATION],
    );

    fill_in_missing_msi_helper(
        entry,
        |e| e.install_source().map(str::to_string),
        |e, x| e.set_install_source(Some(x.as_str())),
        guid,
        &[ip::INSTALLSOURCE],
    );

    fill_in_missing_msi_helper(
        entry,
        |e| e.uninstaller_full_filename().map(str::to_string),
        |e, x| e.set_uninstaller_full_filename(Some(x.as_str())),
        guid,
        &[ip::LOCALPACKAGE],
    );

    fill_in_missing_msi_helper(
        entry,
        |e| e.display_icon().map(str::to_string),
        |e, x| e.set_display_icon(Some(x.as_str())),
        guid,
        &[ip::PRODUCTICON],
    );

    fill_in_missing_msi_helper(
        entry,
        |e| e.about_url.clone(),
        |e, x| e.about_url = Some(x),
        guid,
        &[ip::HELPLINK, ip::URLUPDATEINFO, ip::URLINFOABOUT],
    );

    if entry.install_date.is_min_value() {
        let temp = get_msi(guid, ip::INSTALLDATE);
        if !temp.is_empty() {
            if let Some(date) = parse_msi_install_date(&temp) {
                entry.install_date = date;
            }
        }
    }

    let install_location_whitespace = entry
        .install_location()
        .map(str::trim)
        .is_none_or(str::is_empty);
    if !install_location_whitespace && entry.sorted_executables.is_some() {
        return;
    }

    let Some(paths) = msi_tools::get_installed_component_paths(guid) else {
        return;
    };

    let executables: Vec<String> = paths
        .filenames
        .iter()
        .filter(|x| x.len() >= 4 && x.to_ascii_lowercase().ends_with(".exe"))
        .cloned()
        .collect();

    if !executables.is_empty() {
        let mut added_install_location = false;

        let still_whitespace = entry
            .install_location()
            .map(str::trim)
            .is_none_or(str::is_empty);
        if still_whitespace {
            // GroupBy(Path.GetDirectoryName, OrdinalIgnoreCase): first
            // occurrence order, case-insensitive key equality.
            let mut groups: Vec<Option<String>> = Vec::new();
            let mut seen_keys: std::collections::HashSet<String> = std::collections::HashSet::new();
            for exe in &executables {
                let key = get_directory_name(exe);
                let map_key = key.as_deref().map(str::to_lowercase).unwrap_or_default();
                if seen_keys.insert(map_key) {
                    groups.push(key);
                }
            }

            let mut candidates: Vec<Option<String>> = groups
                .into_iter()
                .filter(|key| {
                    !UninstallToolsGlobalConfig::is_system_directory(key.as_deref().unwrap_or(""))
                })
                .collect();
            candidates.sort_by(|a, b| {
                let pa = machine_type_rank(UninstallToolsGlobalConfig::is_path_inside_program_files(
                    a.as_deref().unwrap_or(""),
                ));
                let pb = machine_type_rank(UninstallToolsGlobalConfig::is_path_inside_program_files(
                    b.as_deref().unwrap_or(""),
                ));
                pb.cmp(&pa).then_with(|| {
                    a.as_deref()
                        .map(|s| s.encode_utf16().count())
                        .unwrap_or(0)
                        .cmp(&b.as_deref().map(|s| s.encode_utf16().count()).unwrap_or(0))
                })
            });
            if let Some(Some(best_key)) = candidates.first() {
                if !best_key.is_empty() {
                    entry.set_install_location(Some(best_key));
                    added_install_location = true;
                }
            }
        }

        let mut executables_to_sort: Vec<String> = executables
            .iter()
            .map(|x| full_path(x))
            .collect();

        if let Some(sorted) = &entry.sorted_executables {
            executables_to_sort.extend(sorted.iter().map(|x| full_path(x)));
        }

        if added_install_location {
            if let Some(loc) = entry.install_location() {
                if let Ok(scan) = scan_directory(Path::new(loc)) {
                    executables_to_sort.extend(scan.executable_files);
                }
            }
        }

        // DistinctBy(FullName, OrdinalIgnoreCase): keep first occurrence.
        let mut seen: HashMap<String, ()> = HashMap::new();
        let mut distinct: Vec<String> = Vec::new();
        for exe in executables_to_sort {
            let key = exe.to_lowercase();
            if seen.insert(key, ()).is_none() {
                distinct.push(exe);
            }
        }

        let sorted = sort_list_executables(distinct, &entry.display_name());
        entry.sorted_executables = Some(sorted);
    }

    let still_whitespace = entry
        .install_location()
        .map(str::trim)
        .is_none_or(str::is_empty);
    if still_whitespace {
        let mut groups: Vec<(String, u32)> = Vec::new();
        let mut index: HashMap<String, usize> = HashMap::new();
        for file in &paths.filenames {
            if !has_extension(file) {
                continue;
            }
            let key = get_directory_name(file).unwrap_or_default();
            let map_key = key.to_lowercase();
            if let Some(&i) = index.get(&map_key) {
                groups[i].1 += 1;
            } else {
                index.insert(map_key, groups.len());
                groups.push((key, 1));
            }
        }

        let mut candidates: Vec<(String, u32)> = groups
            .into_iter()
            .filter(|(key, _)| !UninstallToolsGlobalConfig::is_system_directory(key))
            .collect();
        candidates.sort_by(|a, b| {
            let pa = machine_type_rank(UninstallToolsGlobalConfig::is_path_inside_program_files(&a.0));
            let pb = machine_type_rank(UninstallToolsGlobalConfig::is_path_inside_program_files(&b.0));
            pb.cmp(&pa)
                .then_with(|| b.1.cmp(&a.1))
                .then_with(|| {
                    a.0.encode_utf16()
                        .count()
                        .cmp(&b.0.encode_utf16().count())
                })
        });
        if let Some((best_key, _)) = candidates.first() {
            if !best_key.is_empty() {
                entry.set_install_location(Some(best_key));
            }
        }
    }
}

/// `new DateTime(int.Parse(temp.Substring(0,4)), int.Parse(temp.Substring(4,2)), int.Parse(temp.Substring(6,2)))`.
fn parse_msi_install_date(temp: &str) -> Option<DateTimeValue> {
    if temp.len() < 8 {
        return None;
    }
    let year: i32 = temp.get(0..4)?.parse().ok()?;
    let month: u32 = temp.get(4..6)?.parse().ok()?;
    let day: u32 = temp.get(6..8)?.parse().ok()?;
    // DateTime constructor validates the ranges.
    if !(1..=9999).contains(&year)
        || !(1..=12).contains(&month)
        || !(1..=days_in_month(year, month)).contains(&day)
        || year == 0
    {
        return None;
    }
    Some(DateTimeValue::new(year, month, day, 0, 0, 0))
}

fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

/// C# `UninstallerType`-style enum ordering for `OrderByDescending`:
/// Unknown=0 < X86=1 < X64=2 < Ia64=3 < Arm64=4.
fn machine_type_rank(mt: MachineType) -> i32 {
    match mt {
        MachineType::Unknown => 0,
        MachineType::X86 => 1,
        MachineType::X64 => 2,
        MachineType::Ia64 => 3,
        MachineType::Arm64 => 4,
    }
}
