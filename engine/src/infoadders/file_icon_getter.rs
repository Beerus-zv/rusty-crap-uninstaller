//! Port of `FileIconGetter.cs`.

use app_model::entry::ApplicationUninstallerEntry;
use app_model::uninstaller_type::UninstallerType;

use super::{IMissingInfoAdder, InfoAdderPriority};
use crate::win::icon::try_extract_associated_icon;

pub struct FileIconGetter;

impl IMissingInfoAdder for FileIconGetter {
    fn add_missing_information(&self, entry: &mut ApplicationUninstallerEntry) {
        if entry.icon_bitmap.is_some() {
            return;
        }
        // SdbInst uninstallers do not have any executables to check.
        if entry.uninstaller_kind == UninstallerType::SdbInst {
            return;
        }

        let candidates: Vec<String> = entry
            .sorted_executables
            .as_ref()
            .map(|s| s.iter().take(2).cloned().collect())
            .unwrap_or_default();
        for executable_path in candidates {
            if let Some(exe_icon) = try_extract_associated_icon(Some(executable_path.as_str())) {
                entry.set_display_icon(Some(executable_path.as_str()));
                entry.icon_bitmap = Some(exe_icon);
                return;
            }
        }

        let full = entry.uninstaller_full_filename().map(str::to_string);
        if let Some(unins_icon) = try_extract_associated_icon(full.as_deref()) {
            entry.set_display_icon(full.as_deref());
            entry.icon_bitmap = Some(unins_icon);
        }
    }

    fn required_value_names(&self) -> &'static [&'static str] {
        &["UninstallerFullFilename", "SortedExecutables"]
    }
    fn requires_all_values(&self) -> bool {
        false
    }
    fn always_run(&self) -> bool {
        false
    }
    fn can_produce_value_names(&self) -> &'static [&'static str] {
        &["DisplayIcon", "IconBitmap"]
    }
    fn priority(&self) -> InfoAdderPriority {
        InfoAdderPriority::RunLast
    }
}
