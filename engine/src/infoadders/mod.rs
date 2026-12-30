//! Port of `UninstallTools/Factory/InfoAdders/`.
//!
//! Each adder fills missing fields of an `ApplicationUninstallerEntry`. The
//! manager orders them by priority, checks their required/produced property
//! names against a default-value cache, and re-runs from the top after every
//! successful mutation.

pub mod app_executables_searcher;
pub mod basic_icon_getter;
pub mod certificate_getter;
pub mod executable_attribute_extractor;
pub mod fast_size_generator;
pub mod file_icon_getter;
pub mod generate_steam_helper_strings;
pub mod inno_setup_quiet_uninstall_string_generator;
pub mod install_date_adder;
pub mod install_location_generator;
pub mod is64_bit_getter;
pub mod known_name_icon_getter;
pub mod manager;
pub mod msi_info_adder;
pub mod msi_uninstall_string_generator;
pub mod nsis_quiet_uninstall_string_generator;
pub mod predefined_app_quiet_uninstall_string_generator;
pub mod props;
pub mod quiet_uninstall_string_copier;
pub mod simple_delete_uninstall_string_generator;
pub mod uninstaller_searcher;
pub mod uninstaller_type_adder;
pub mod util;
pub mod version_cleaner;
pub mod web_browser_marker;

#[cfg(test)]
mod tests;

use app_model::entry::ApplicationUninstallerEntry;

/// C# `InfoAdderPriority`. Higher values run first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[repr(i32)]
pub enum InfoAdderPriority {
    RunDeadLast = -2,
    RunLast = -1,
    Normal = 0,
    RunFirst = 1,
}

impl InfoAdderPriority {
    pub fn value(self) -> i32 {
        self as i32
    }
}

/// `IMissingInfoAdder`.
pub trait IMissingInfoAdder: Send + Sync {
    fn add_missing_information(&self, target: &mut ApplicationUninstallerEntry);
    fn required_value_names(&self) -> &'static [&'static str];
    fn requires_all_values(&self) -> bool;
    fn always_run(&self) -> bool;
    fn can_produce_value_names(&self) -> &'static [&'static str];
    fn priority(&self) -> InfoAdderPriority;
}

/// Reflection scan equivalent: every concrete adder, in the C# file order
/// (`OrderByDescending` on priority is a stable sort).
pub fn create_adders() -> Vec<Box<dyn IMissingInfoAdder>> {
    let mut adders: Vec<Box<dyn IMissingInfoAdder>> = vec![
        Box::new(app_executables_searcher::AppExecutablesSearcher),
        Box::new(basic_icon_getter::BasicIconGetter),
        Box::new(executable_attribute_extractor::ExecutableAttributeExtractor),
        Box::new(fast_size_generator::FastSizeGenerator::default()),
        Box::new(file_icon_getter::FileIconGetter),
        Box::new(generate_steam_helper_strings::GenerateSteamHelperStrings),
        Box::new(inno_setup_quiet_uninstall_string_generator::InnoSetupQuietUninstallStringGenerator),
        Box::new(install_date_adder::InstallDateAdder),
        Box::new(install_location_generator::InstallLocationGenerator),
        Box::new(is64_bit_getter::Is64BitGetter),
        Box::new(known_name_icon_getter::KnownNameIconGetter),
        Box::new(msi_info_adder::MsiInfoAdder),
        Box::new(msi_uninstall_string_generator::MsiUninstallStringGenerator),
        Box::new(nsis_quiet_uninstall_string_generator::NsisQuietUninstallStringGenerator),
        Box::new(predefined_app_quiet_uninstall_string_generator::PredefinedAppQuietUninstallStringGenerator),
        Box::new(quiet_uninstall_string_copier::QuietUninstallStringCopier),
        Box::new(simple_delete_uninstall_string_generator::SimpleDeleteUninstallStringGenerator),
        Box::new(uninstaller_searcher::UninstallerSearcher),
        Box::new(uninstaller_type_adder::UninstallerTypeAdder),
        Box::new(version_cleaner::VersionCleaner),
        Box::new(web_browser_marker::WebBrowserMarker),
    ];
    adders.sort_by(|a, b| b.priority().cmp(&a.priority()));
    adders
}
