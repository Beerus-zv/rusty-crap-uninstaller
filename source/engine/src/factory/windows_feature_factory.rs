//! Port of `UninstallTools/Factory/WindowsFeatureFactory.cs`.

use std::sync::mpsc;
use std::time::Duration;

use app_model::config::UninstallToolsGlobalConfig;
use app_model::entry::ApplicationUninstallerEntry;
use app_model::localisation;
use app_model::progress::ListGenerationCallback;
use app_model::uninstaller_type::UninstallerType;
use kloc_tools::io::dism_tools;
use kloc_tools::io::wmi_queries;
use kloc_tools::io::windows_feature_info::WindowsFeatureInfo;
use kloc_tools::tools::machine_type::MachineType;
use kloc_tools::tools::process_tools;
use kloc_tools::tools::windows_tools;

use super::i_uninstaller_factory::{IIndependantUninstallerFactory, IUninstallerFactory};

/// `Environment.OSVersion.Version` via `GetVersionExW`.
fn get_windows_version() -> Option<windows_tools::Version> {
    use windows::Win32::System::SystemInformation::{GetVersionExW, OSVERSIONINFOW};
    let mut info = OSVERSIONINFOW {
        dwOSVersionInfoSize: std::mem::size_of::<OSVERSIONINFOW>() as u32,
        ..Default::default()
    };
    // SAFETY: `info` is a writable OSVERSIONINFOW with dwOSVersionInfoSize set.
    unsafe { GetVersionExW(&mut info) }.ok()?;
    Some((
        info.dwMajorVersion as i32,
        info.dwMinorVersion as i32,
        info.dwBuildNumber as i32,
        -1,
    ))
}

/// `WindowsFeatureFactory`.
pub struct WindowsFeatureFactory;

impl WindowsFeatureFactory {
    /// `WindowsFeatureFactory.GetUninstallerEntries` queries WMI on a worker
    /// thread. Errors and the 40 second timeout are returned so the caller can
    /// surface the same messages the C# factory raises.
    pub fn query_windows_features() -> Result<Vec<WindowsFeatureInfo>, String> {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let result = wmi_queries::get_windows_features();
            let _ = tx.send(result);
        });
        match rx.recv_timeout(Duration::from_secs(40)) {
            Ok(Ok(features)) => Ok(features),
            Ok(Err(err)) => Err(format!(
                "Error while collecting Windows Features. If Windows Update is running wait until it finishes and try again. If the error persists try restarting your computer. In case nothing helps, read the KB957310 article. ({err})"
            )),
            Err(_) => Err(
                "WMI query has hung while collecting Windows Features, try restarting your computer. If the error persists read the KB957310 article."
                    .to_string(),
            ),
        }
    }

    pub fn map_feature(
        feature: &WindowsFeatureInfo,
        is_64_bit_process: bool,
    ) -> ApplicationUninstallerEntry {
        let mut entry = ApplicationUninstallerEntry::new();
        let raw = if !feature.display_name.is_empty() {
            feature.display_name.as_str()
        } else {
            feature.feature_name.as_str()
        };
        entry.set_raw_display_name(Some(raw));
        entry.comment = feature.description.clone();
        entry.set_uninstall_string(Some(&dism_tools::get_dism_uninstall_string(
            &feature.feature_name,
            false,
        )));
        entry.quiet_uninstall_string = Some(dism_tools::get_dism_uninstall_string(
            &feature.feature_name,
            true,
        ));
        entry.uninstaller_kind = UninstallerType::WindowsFeature;
        entry.publisher = Some("Microsoft Corporation".to_string());
        entry.is_valid = true;
        entry.is64_bit = if is_64_bit_process {
            MachineType::X64
        } else {
            MachineType::X86
        };
        entry.set_rating_id(Some(&format!("WindowsFeature_{}", feature.feature_name)));
        entry
    }
}

impl IUninstallerFactory for WindowsFeatureFactory {
    fn get_uninstaller_entries(
        &self,
        _progress_callback: Option<&ListGenerationCallback>,
    ) -> Vec<ApplicationUninstallerEntry> {
        let mut results = Vec::new();
        let Some(os_version) = get_windows_version() else {
            return results;
        };
        if os_version < windows_tools::WINDOWS7 {
            return results;
        }
        let features = match Self::query_windows_features() {
            Ok(f) => f,
            Err(_) => return results,
        };
        let is64 = process_tools::is_64_bit_process();
        for feature in features.iter().filter(|f| f.enabled) {
            results.push(Self::map_feature(feature, is64));
        }
        results
    }
}

impl IIndependantUninstallerFactory for WindowsFeatureFactory {
    fn is_enabled(&self) -> bool {
        UninstallToolsGlobalConfig::scan_win_features()
    }

    fn display_name(&self) -> String {
        localisation::PROGRESS_APP_STORES_WIN_FEATURES.to_string()
    }
}
