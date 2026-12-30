//! Port of `BasicIconGetter.cs`.

use app_model::entry::ApplicationUninstallerEntry;
use app_model::entry_tools;
use kloc_tools::tools::process_tools;

use super::IMissingInfoAdder;
use super::InfoAdderPriority;
use crate::win::icon::try_extract_associated_icon;

pub struct BasicIconGetter;

impl IMissingInfoAdder for BasicIconGetter {
    fn add_missing_information(&self, entry: &mut ApplicationUninstallerEntry) {
        if entry.icon_bitmap.is_some() {
            return;
        }

        let display_icon = match entry.display_icon() {
            Some(v) if !v.is_empty() => v.to_string(),
            _ => return,
        };
        if entry_tools::path_points_to_msi_exec(Some(&display_icon)) {
            return;
        }

        let mut result_filename: Option<String> = None;

        if std::path::Path::new(&display_icon).is_file() {
            result_filename = Some(display_icon.clone());
        }

        if result_filename.is_none() {
            if let Ok(cmd) = process_tools::separate_args_from_command(&display_icon) {
                if !cmd.file_name.is_empty() && std::path::Path::new(&cmd.file_name).is_file() {
                    result_filename = Some(cmd.file_name);
                }
            }
        }

        if let Some(icon) = try_extract_associated_icon(result_filename.as_deref()) {
            entry.set_display_icon(result_filename.as_deref());
            entry.icon_bitmap = Some(icon);
        }
    }

    fn required_value_names(&self) -> &'static [&'static str] {
        &["DisplayIcon"]
    }
    fn requires_all_values(&self) -> bool {
        true
    }
    fn always_run(&self) -> bool {
        false
    }
    fn can_produce_value_names(&self) -> &'static [&'static str] {
        &["DisplayIcon", "IconBitmap"]
    }
    fn priority(&self) -> InfoAdderPriority {
        InfoAdderPriority::RunFirst
    }
}
