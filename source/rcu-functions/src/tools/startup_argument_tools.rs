//! Port of `Functions/Tools/StartupArgumentTools.cs`.

use std::path::Path;

/// `StartupArgumentTools.GetStartupUninstallListPath`: the first argument
/// after the executable, iff it is an existing `.bcul` file.
pub fn get_startup_uninstall_list_path(command_line_args: &[String]) -> Option<String> {
    let candidate = command_line_args.get(1)?;
    if candidate.trim().is_empty() {
        return None;
    }
    if !candidate.to_ascii_lowercase().ends_with(".bcul") {
        return None;
    }
    if Path::new(candidate).is_file() {
        Some(candidate.clone())
    } else {
        None
    }
}
