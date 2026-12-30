//! Port of `SimpleDeleteUninstallStringGenerator.cs`.

use std::path::Path;
use std::sync::OnceLock;

use app_model::config::UninstallToolsGlobalConfig;
use app_model::entry::ApplicationUninstallerEntry;
use app_model::uninstaller_type::UninstallerType;

use super::util::full_path;
use super::{IMissingInfoAdder, InfoAdderPriority};

struct UniversalUninstaller {
    filename: Option<String>,
    available: bool,
}

fn universal_uninstaller() -> &'static UniversalUninstaller {
    static STATE: OnceLock<UniversalUninstaller> = OnceLock::new();
    STATE.get_or_init(|| {
        let filename = combine(UninstallToolsGlobalConfig::assembly_location(), "RcuUniversalUninstaller.exe");
        let available = Path::new(&filename).is_file();
        UniversalUninstaller {
            filename: Some(full_path(&filename)),
            available,
        }
    })
}

fn combine(a: &str, b: &str) -> String {
    format!("{}\\{b}", a.trim_end_matches(['\\', '/']))
}

pub struct SimpleDeleteUninstallStringGenerator;

impl IMissingInfoAdder for SimpleDeleteUninstallStringGenerator {
    fn add_missing_information(&self, target: &mut ApplicationUninstallerEntry) {
        if target.uninstaller_kind != UninstallerType::SimpleDelete {
            return;
        }
        let state = universal_uninstaller();
        let install_location = target.install_location().unwrap_or("").to_string();

        if target.uninstall_string_opt().is_none() {
            let s = if state.available {
                get_new_uninstall_string(state, &install_location, false)
            } else {
                get_old_simple_delete_string(&install_location, false)
            };
            target.set_uninstall_string(Some(&s));
        }

        if target.quiet_uninstall_string.is_none() {
            let s = if state.available {
                get_new_uninstall_string(state, &install_location, true)
            } else {
                get_old_simple_delete_string(&install_location, true)
            };
            target.quiet_uninstall_string = Some(s);
        }
    }

    fn required_value_names(&self) -> &'static [&'static str] {
        &["UninstallerKind", "InstallLocation"]
    }
    fn requires_all_values(&self) -> bool {
        true
    }
    fn always_run(&self) -> bool {
        false
    }
    fn can_produce_value_names(&self) -> &'static [&'static str] {
        &["UninstallString", "QuietUninstallString"]
    }
    fn priority(&self) -> InfoAdderPriority {
        InfoAdderPriority::RunDeadLast
    }
}

fn get_new_uninstall_string(
    state: &UniversalUninstaller,
    install_location: &str,
    quiet: bool,
) -> String {
    let filename = state.filename.as_deref().unwrap_or("");
    if quiet {
        format!("\"{filename}\" /Q \"{install_location}\\\"")
    } else {
        format!("\"{filename}\" \"{install_location}\\\"")
    }
}

fn get_old_simple_delete_string(install_location: &str, quiet: bool) -> String {
    if quiet {
        format!("cmd.exe /C del /F /S /Q \"{install_location}\\\"")
    } else {
        format!("cmd.exe /C del /S \"{install_location}\\\" && pause")
    }
}
