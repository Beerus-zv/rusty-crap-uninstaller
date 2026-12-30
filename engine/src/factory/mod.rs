//! Port of `UninstallTools/Factory/*`.

pub mod application_entry_tools;
pub mod application_uninstaller_factory;
pub mod application_uninstaller_factory_cache;
pub mod chocolatey_factory;
pub mod concurrent_application_factory;
pub mod directory_factory;
pub mod factory_threaded_helpers;
pub mod factory_tools;
pub mod i_uninstaller_factory;
pub mod oculus_factory;
pub mod predefined_factory;
pub mod registry_factory;
pub mod scoop_factory;
pub mod script_factory;
pub mod steam_factory;
pub mod store_app_factory;
pub mod windows_feature_factory;
pub mod windows_update_factory;

pub use application_uninstaller_factory::{
    attach_startup_entries, get_uninstaller_entries, merge_results,
};
pub use application_uninstaller_factory_cache::{
    app_info_cache_enabled, clear_app_info_cache, reload_app_info_cache,
    set_app_info_cache_enabled, with_app_info_cache, ApplicationUninstallerFactoryCache,
};
pub use i_uninstaller_factory::{IIndependantUninstallerFactory, IUninstallerFactory};
