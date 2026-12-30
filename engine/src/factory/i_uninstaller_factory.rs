//! Port of `UninstallTools/Factory/IUninstallerFactory.cs`.

use app_model::entry::ApplicationUninstallerEntry;
use app_model::progress::ListGenerationCallback;

/// `IUninstallerFactory`.
pub trait IUninstallerFactory: Send + Sync {
    /// `GetUninstallerEntries(ListGenerationProgress.ListGenerationCallback)`.
    /// The C# callback may be null; `None` models that.
    fn get_uninstaller_entries(
        &self,
        progress_callback: Option<&ListGenerationCallback>,
    ) -> Vec<ApplicationUninstallerEntry>;
}

/// `IIndependantUninstallerFactory`.
pub trait IIndependantUninstallerFactory: IUninstallerFactory {
    /// `IsEnabled()`.
    fn is_enabled(&self) -> bool;
    /// `DisplayName`.
    fn display_name(&self) -> String;
}
