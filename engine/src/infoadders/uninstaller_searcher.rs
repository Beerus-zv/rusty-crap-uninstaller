//! Port of `UninstallerSearcher.cs`.

use std::path::Path;

use app_model::entry::ApplicationUninstallerEntry;

use super::util::{get_file_name, get_file_name_without_extension};
use super::{IMissingInfoAdder, InfoAdderPriority};

const UNINSTALLER_FILTERS: &[&str] = &["unins0", "uninstall", "uninst", "uninstaller"];

pub struct UninstallerSearcher;

impl IMissingInfoAdder for UninstallerSearcher {
    fn add_missing_information(&self, target: &mut ApplicationUninstallerEntry) {
        if target
            .uninstall_string_opt()
            .is_some_and(|s| !s.is_empty())
        {
            return;
        }
        let Some(sorted) = target.sorted_executables.clone() else {
            return;
        };

        let mut files = sorted;
        if let Some(loc) = target.install_location() {
            files.extend(find_extra_executables(loc));
        }

        for file in files {
            let name = get_file_name_without_extension(&file);
            if name.is_empty() {
                continue;
            }
            let lower = name.to_lowercase();
            if UNINSTALLER_FILTERS.iter().any(|filter| {
                let f = filter.to_lowercase();
                lower.starts_with(&f) || lower.ends_with(&f)
            }) {
                target.set_uninstall_string(Some(&file));
                return;
            }
        }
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
        &["UninstallString"]
    }
    fn priority(&self) -> InfoAdderPriority {
        InfoAdderPriority::RunLast
    }
}

fn find_extra_executables(directory_path: &str) -> Vec<String> {
    if !Path::new(directory_path).is_dir() {
        return Vec::new();
    }
    let Ok(entries) = std::fs::read_dir(directory_path) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let name = get_file_name(&path.to_string_lossy());
        if name.len() >= 4 && name.to_ascii_lowercase().ends_with(".bat") && !path.is_dir() {
            out.push(path.to_string_lossy().into_owned());
        }
    }
    out
}
