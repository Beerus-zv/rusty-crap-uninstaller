//! Port of `ExecutableAttributeExtractor.cs`.

use app_model::entry::ApplicationUninstallerEntry;
use app_model::entry_tools;
use kloc_tools::string_tools;

use super::{IMissingInfoAdder, InfoAdderPriority};
use crate::win::file_version::get_version_info;

pub struct ExecutableAttributeExtractor;

impl IMissingInfoAdder for ExecutableAttributeExtractor {
    fn add_missing_information(&self, target: &mut ApplicationUninstallerEntry) {
        let Some(sorted) = &target.sorted_executables else {
            return;
        };
        if sorted.is_empty() {
            return;
        }
        let first = sorted[0].clone();
        fill_information_from_file_attribs(target, &first, true);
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
        &["RawDisplayName", "DisplayVersion", "Publisher"]
    }
    fn priority(&self) -> InfoAdderPriority {
        InfoAdderPriority::RunLast
    }
}

fn is_unpopulated(field: Option<&str>, only_unpopulated: bool) -> bool {
    if !only_unpopulated {
        return true;
    }
    match field {
        Some(v) => v.trim().is_empty(),
        None => true,
    }
}

/// `FillInformationFromFileAttribs(targetEntry, infoSourceFilename, onlyUnpopulated)`.
pub fn fill_information_from_file_attribs(
    target_entry: &mut ApplicationUninstallerEntry,
    info_source_filename: &str,
    only_unpopulated: bool,
) {
    let Ok(ver_info) = get_version_info(info_source_filename) else {
        return;
    };

    let trim_opt = |v: &Option<String>| v.as_deref().map(str::trim).map(str::to_string);

    let company_name = trim_opt(&ver_info.company_name);
    if is_unpopulated(target_entry.publisher.as_deref(), only_unpopulated)
        && company_name.as_deref().is_some_and(|s| !s.is_empty())
    {
        target_entry.publisher = company_name;
    }

    if is_unpopulated(target_entry.raw_display_name(), only_unpopulated) {
        let file_description = ver_info
            .file_description
            .as_deref()
            .map(str::trim)
            .map(string_tools::strip_string_from_version_number);
        let product_name = trim_opt(&ver_info.product_name);
        if let Some(fd) = file_description.as_deref().filter(|s| !s.is_empty()) {
            if let Some(pn) = product_name.as_deref().filter(|s| !s.is_empty()) {
                if pn.encode_utf16().count() > fd.encode_utf16().count() {
                    target_entry.set_raw_display_name(Some(pn));
                } else {
                    target_entry.set_raw_display_name(Some(fd));
                }
            } else {
                target_entry.set_raw_display_name(Some(fd));
            }
        } else if let Some(pn) = product_name.as_deref().filter(|s| !s.is_empty()) {
            target_entry.set_raw_display_name(Some(pn));
        }
    }

    let comment = trim_opt(&ver_info.comments);
    if is_unpopulated(target_entry.comment.as_deref(), only_unpopulated)
        && comment.as_deref().is_some_and(|s| !s.is_empty())
    {
        target_entry.comment = comment;
    }

    if is_unpopulated(target_entry.display_version.as_deref(), only_unpopulated) {
        let product_version = trim_opt(&ver_info.product_version)
            .filter(|s| !s.is_empty())
            .or_else(|| trim_opt(&ver_info.file_version).filter(|s| !s.is_empty()));
        if let Some(pv) = product_version {
            target_entry.display_version = entry_tools::cleanup_display_version(Some(&pv));
        }
    }
}
