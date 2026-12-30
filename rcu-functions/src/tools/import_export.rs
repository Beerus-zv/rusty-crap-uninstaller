//! Port of `Functions/Tools/ImportExport.cs`.

use app_model::entry::ApplicationUninstallerEntry;
use kloc_tools::tools::guid_tools;

/// `ImportExport.CopyToClipboard`: sorts lines ordinally and joins with CRLF.
/// Returns the clipboard payload; `None` means there was nothing to copy
/// (the caller shows `MessageBoxes.NothingToCopy`).
pub fn clipboard_text(input_lines: Vec<String>) -> Option<String> {
    let mut lines = input_lines;
    lines.sort();
    let text = lines.join("\r\n");
    if text.is_empty() { None } else { Some(text) }
}

pub fn names_text(items: &[ApplicationUninstallerEntry]) -> Option<String> {
    clipboard_text(items.iter().map(|z| z.display_name()).collect())
}

pub fn reg_keys_text(items: &[ApplicationUninstallerEntry]) -> Option<String> {
    clipboard_text(
        items
            .iter()
            .map(|z| z.registry_path.clone().unwrap_or_default())
            .collect(),
    )
}

pub fn uninstall_strings_text(items: &[ApplicationUninstallerEntry]) -> Option<String> {
    clipboard_text(
        items
            .iter()
            .map(|z| z.uninstall_string().to_string())
            .collect(),
    )
}

pub fn guids_text(items: &[ApplicationUninstallerEntry]) -> Option<String> {
    clipboard_text(
        items
            .iter()
            .map(|z| guid_tools::format_guid(&z.bundle_provider_key).to_uppercase())
            .collect(),
    )
}

pub fn full_information_text(items: &[ApplicationUninstallerEntry]) -> Option<String> {
    clipboard_text(items.iter().map(|z| z.to_long_string()).collect())
}
