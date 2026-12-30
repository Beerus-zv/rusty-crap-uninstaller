//! Port of `UninstallTools/Factory/PredefinedFactory.cs`.

use app_model::config::UninstallToolsGlobalConfig;
use app_model::entry::ApplicationUninstallerEntry;
use app_model::localisation;
use app_model::progress::ListGenerationCallback;

use super::i_uninstaller_factory::{IIndependantUninstallerFactory, IUninstallerFactory};

/// `PredefinedFactory`: entries come from `ApplicationUninstallerEntry` XML
/// templates processed by `UninstallTools`. The factory itself returns an
/// empty set; templates are loaded by the GUI-side template logic.
pub struct PredefinedFactory;

impl IUninstallerFactory for PredefinedFactory {
    fn get_uninstaller_entries(
        &self,
        _progress_callback: Option<&ListGenerationCallback>,
    ) -> Vec<ApplicationUninstallerEntry> {
        Vec::new()
    }
}

impl IIndependantUninstallerFactory for PredefinedFactory {
    fn is_enabled(&self) -> bool {
        UninstallToolsGlobalConfig::scan_pre_defined()
    }

    fn display_name(&self) -> String {
        localisation::PROGRESS_APP_STORES_TEMPLATES.to_string()
    }
}
