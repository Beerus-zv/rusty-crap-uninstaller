//! Port of `MsiUninstallStringGenerator.cs` (and `UninstallManager.GetMsiString`).

use app_model::entry::ApplicationUninstallerEntry;
use app_model::uninstaller_type::UninstallerType;
use kloc_tools::io::msi_tools;
use kloc_tools::tools::guid_tools::{self, GuidBytes};

use super::{IMissingInfoAdder, InfoAdderPriority};

/// C# `MsiUninstallModes`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MsiUninstallModes {
    InstallModify,
    QuietUninstall,
    Uninstall,
}

/// `UninstallManager.GetMsiString(Guid bundleProviderKey, MsiUninstallModes mode)`.
pub fn get_msi_string(bundle_provider_key: &GuidBytes, mode: MsiUninstallModes) -> String {
    if *bundle_provider_key == guid_tools::EMPTY {
        return String::new();
    }
    let b = msi_tools::guid_to_b_string(bundle_provider_key);
    match mode {
        MsiUninstallModes::InstallModify => format!("MsiExec.exe /I{b}"),
        MsiUninstallModes::QuietUninstall => {
            format!("MsiExec.exe /qb /X{b} REBOOT=ReallySuppress /norestart")
        }
        MsiUninstallModes::Uninstall => format!("MsiExec.exe /X{b}"),
    }
}

pub struct MsiUninstallStringGenerator;

impl IMissingInfoAdder for MsiUninstallStringGenerator {
    fn add_missing_information(&self, target: &mut ApplicationUninstallerEntry) {
        if target.uninstaller_kind != UninstallerType::Msiexec {
            return;
        }

        if target.uninstall_string_opt().is_none_or(str::is_empty) {
            let s = get_msi_string(&target.bundle_provider_key, MsiUninstallModes::Uninstall);
            target.set_uninstall_string(Some(&s));
        }

        if target
            .quiet_uninstall_string
            .as_deref()
            .is_none_or(str::is_empty)
        {
            target.quiet_uninstall_string = Some(get_msi_string(
                &target.bundle_provider_key,
                MsiUninstallModes::QuietUninstall,
            ));
        }
    }

    fn required_value_names(&self) -> &'static [&'static str] {
        &["UninstallerKind", "BundleProviderKey"]
    }
    fn requires_all_values(&self) -> bool {
        true
    }
    fn always_run(&self) -> bool {
        false
    }
    fn can_produce_value_names(&self) -> &'static [&'static str] {
        &["QuietUninstallString", "UninstallString"]
    }
    fn priority(&self) -> InfoAdderPriority {
        InfoAdderPriority::Normal
    }
}
