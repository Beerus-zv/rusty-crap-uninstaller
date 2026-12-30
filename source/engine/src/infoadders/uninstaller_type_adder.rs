//! Port of `UninstallerTypeAdder.cs`.

use std::path::Path;
use std::sync::OnceLock;

use app_model::entry::ApplicationUninstallerEntry;
use app_model::entry_tools;
use app_model::uninstaller_type::UninstallerType;
use kloc_tools::extensions::string_ext::{self, Comparison};
use kloc_tools::tools::process_start_command::ProcessStartCommand;
use regex::Regex;

use super::util::{
    contains_ignore_case, ends_with_ignore_case, get_file_name_without_extension, is_path_rooted,
};
use super::{IMissingInfoAdder, InfoAdderPriority};

fn inno_setup_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"unins\d\d\d").expect("static regex"))
}

pub struct UninstallerTypeAdder;

impl IMissingInfoAdder for UninstallerTypeAdder {
    fn add_missing_information(&self, target: &mut ApplicationUninstallerEntry) {
        if target.uninstaller_kind != UninstallerType::Unknown {
            return;
        }

        let kind = {
            let uninstall_string = target
                .uninstall_string_opt()
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    target
                        .quiet_uninstall_string
                        .as_deref()
                        .filter(|s| !s.is_empty())
                });
            if let Some(s) = uninstall_string {
                get_uninstaller_type(s)
            } else if target
                .install_location()
                .is_some_and(|loc| !loc.is_empty())
            {
                // No valid uninstaller: tell the simple delete adder to do its job.
                UninstallerType::SimpleDelete
            } else {
                UninstallerType::Unknown
            }
        };
        target.uninstaller_kind = kind;
    }

    fn required_value_names(&self) -> &'static [&'static str] {
        &["UninstallString", "QuietUninstallString", "InstallLocation"]
    }
    fn requires_all_values(&self) -> bool {
        false
    }
    fn always_run(&self) -> bool {
        false
    }
    fn can_produce_value_names(&self) -> &'static [&'static str] {
        &["UninstallerKind"]
    }
    fn priority(&self) -> InfoAdderPriority {
        InfoAdderPriority::RunLast
    }
}

/// `UninstallerTypeAdder.GetUninstallerType(uninstallString)`.
pub fn get_uninstaller_type(uninstall_string: &str) -> UninstallerType {
    if entry_tools::path_points_to_msi_exec(Some(uninstall_string))
        || string_ext::contains_all(
            uninstall_string,
            &[r"\Package Cache\{", r"}\", ".exe"],
            Comparison::OrdinalIgnoreCase,
        )
    {
        return UninstallerType::Msiexec;
    }

    if contains_ignore_case(uninstall_string, "sdbinst")
        && contains_ignore_case(uninstall_string, ".sdb")
    {
        return UninstallerType::SdbInst;
    }

    if contains_ignore_case(uninstall_string, r"InstallShield Installation Information\{") {
        return UninstallerType::InstallShield;
    }

    if contains_ignore_case(uninstall_string, "powershell.exe")
        || contains_ignore_case(uninstall_string, ".ps1")
    {
        return UninstallerType::PowerShell;
    }

    if let Some(ps) = ProcessStartCommand::try_parse(uninstall_string) {
        if is_path_rooted(&ps.file_name) && Path::new(&ps.file_name).is_file() {
            let file_name = get_file_name_without_extension(&ps.file_name);
            // Detect Inno Setup: `uninsNNN` and an existing .dat log.
            if inno_setup_regex().is_match(&file_name) && ps.file_name.len() >= 3 {
                let mut dat = ps.file_name.clone();
                let new_len = dat.len() - 3;
                dat.truncate(new_len);
                dat.push_str("dat");
                if Path::new(&dat).is_file() {
                    return UninstallerType::InnoSetup;
                }
            }

            // Detect NSIS Nullsoft: search the raw bytes in bounded chunks
            // instead of loading and lossy-decoding the whole executable.
            if file_contains_ascii_needle(Path::new(&ps.file_name), b"Nullsoft") {
                return UninstallerType::Nsis;
            }
        }
    }

    UninstallerType::Unknown
}

/// Case-sensitive byte search over a file using a fixed buffer with overlap.
/// Returns false on open/read errors, matching the old `fs::read` failure path.
fn file_contains_ascii_needle(path: &Path, needle: &[u8]) -> bool {
    use std::io::Read;
    if needle.is_empty() {
        return true;
    }
    let Ok(mut file) = std::fs::File::open(path) else {
        return false;
    };
    let mut buf = vec![0u8; 64 * 1024];
    let mut carry = 0usize;
    loop {
        let read = match file.read(&mut buf[carry..]) {
            Ok(0) => return false,
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return false,
        };
        let filled = carry + read;
        if buf[..filled]
            .windows(needle.len())
            .any(|w| w == needle)
        {
            return true;
        }
        let keep = (needle.len() - 1).min(filled);
        buf.copy_within(filled - keep..filled, 0);
        carry = keep;
    }
}

// Keeps the ignore-case suffix helper visible for tests and future adders.
#[allow(dead_code)]
fn _suffix_anchor(value: &str) -> bool {
    ends_with_ignore_case(value, ".exe")
}
