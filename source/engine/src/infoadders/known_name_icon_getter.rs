//! Port of `KnownNameIconGetter.cs`.

use std::path::Path;

use app_model::entry::ApplicationUninstallerEntry;
use app_model::uninstaller_type::UninstallerType;

use super::util::combine_path;
use super::{IMissingInfoAdder, InfoAdderPriority};
use crate::win::icon::try_extract_associated_icon;

const ICON_NAMES: &[&str] = &[
    "DisplayIcon.ico",
    "Icon.ico",
    "app.ico",
    "appicon.ico",
    "application.ico",
    "logo.ico",
];

pub struct KnownNameIconGetter;

impl IMissingInfoAdder for KnownNameIconGetter {
    fn add_missing_information(&self, entry: &mut ApplicationUninstallerEntry) {
        if entry.icon_bitmap.is_some() {
            return;
        }
        if entry.uninstaller_kind == UninstallerType::SdbInst {
            return;
        }

        let dirs = [
            entry.install_location().map(str::to_string),
            entry.uninstaller_location().map(str::to_string),
        ];

        for target_dir in dirs.into_iter().flatten() {
            if target_dir.is_empty() || !Path::new(&target_dir).is_dir() {
                continue;
            }
            for icon_name in ICON_NAMES {
                let combined = combine_path(&target_dir, icon_name);
                if !Path::new(&combined).is_file() {
                    continue;
                }
                if let Some(icon) = try_extract_associated_icon(Some(&combined)) {
                    entry.icon_bitmap = Some(icon);
                    entry.set_display_icon(Some(&combined));
                    return;
                }
            }
        }
    }

    fn required_value_names(&self) -> &'static [&'static str] {
        &["UninstallerLocation", "InstallLocation"]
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
        InfoAdderPriority::Normal
    }
}
