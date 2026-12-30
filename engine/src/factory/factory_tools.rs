//! Port of `UninstallTools/Factory/FactoryTools.cs`.

use std::collections::HashMap;
use std::path::Path;
use std::process::{Command, Stdio};

use app_model::entry::ApplicationUninstallerEntry;
use app_model::uninstaller_type::UninstallerType;
use kloc_tools::extensions::string_ext;
use kloc_tools::tools::guid_tools::GuidBytes;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn decode_utf16le(bytes: &[u8]) -> String {
    let mut units: Vec<u16> = Vec::with_capacity(bytes.len() / 2);
    for chunk in bytes.chunks_exact(2) {
        units.push(u16::from_le_bytes([chunk[0], chunk[1]]));
    }
    // Strip a UTF-16LE BOM if an external helper emitted one.
    if units.first() == Some(&0xFEFF) {
        units.remove(0);
    }
    String::from_utf16_lossy(&units)
}

/// Decode bytes with the system ANSI code page (`Encoding.Default`).
/// Windows-1252 is the closest match in the offline crate set.
pub(crate) fn decode_ansi(bytes: &[u8]) -> String {
    let (text, _, _) = encoding_rs::WINDOWS_1252.decode(bytes);
    text.into_owned()
}

/// Run a helper and capture stdout bytes with no window. `None` on spawn
/// failure. The caller decides how to decode the bytes.
pub(crate) fn run_and_capture_stdout(filename: &str, args: &str) -> Option<(Vec<u8>, Option<i32>)> {
    let mut cmd = Command::new(filename);
    if !args.is_empty() {
        // C# `ProcessStartInfo.Arguments` is a raw command line; helpers such
        // as SteamHelper take multiple switches (`l /i`). `raw_arg` preserves
        // quoting and spacing instead of wrapping the whole string as one argv.
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.raw_arg(args);
        }
        #[cfg(not(windows))]
        {
            for part in args.split_whitespace() {
                cmd.arg(part);
            }
        }
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let output = cmd.output().ok()?;
    Some((output.stdout, output.status.code()))
}

/// `FactoryTools.StartHelperAndReadOutput`. Only used with helpers that
/// output UTF-16LE and use exit code 0 as success.
pub(crate) fn start_helper_and_read_output(filename: &str, args: &str) -> Option<String> {
    if !Path::new(filename).is_file() {
        return None;
    }
    let (bytes, code) = match run_and_capture_stdout(filename, args) {
        Some(v) => v,
        None => {
            PrintHelperError::print(filename);
            return None;
        }
    };
    let output = decode_utf16le(&bytes);
    if code == Some(0) {
        Some(output)
    } else {
        None
    }
}

/// `PremadeDialogs.GenericError` surfaces the Win32 spawn failure. Kept as a
/// stderr line so the console output stays clean.
struct PrintHelperError;

impl PrintHelperError {
    fn print(filename: &str) {
        eprintln!("Failed to start helper: {filename}");
    }
}

/// `FactoryTools.ExtractAppDataSetsFromHelperOutput`.
pub(crate) fn extract_app_data_sets_from_helper_output(
    helper_output: &str,
) -> Vec<HashMap<String, String>> {
    let mut all_parts: Vec<&str> = string_ext::split_newlines(helper_output, false);
    let mut results: Vec<HashMap<String, String>> = Vec::new();
    while !all_parts.is_empty() {
        let count = all_parts
            .iter()
            .take_while(|x| !x.is_empty())
            .count();
        let single_app_parts: Vec<&str> = all_parts[..count].to_vec();
        all_parts = if count + 1 >= all_parts.len() {
            Vec::new()
        } else {
            all_parts[count + 1..].to_vec()
        };

        if single_app_parts.is_empty() {
            continue;
        }

        let mut data: HashMap<String, String> = HashMap::new();
        for x in single_app_parts.iter().filter(|x| x.contains(':')) {
            let idx = x.find(':').unwrap_or(0);
            let key = x[..idx].trim().to_string();
            let value = x[idx + 1..].trim().to_string();
            data.insert(key, value);
        }
        results.push(data);
    }
    results
}

/// `FactoryTools.CheckIsValid`.
pub(crate) fn check_is_valid(
    target: &ApplicationUninstallerEntry,
    msi_products: Option<&[GuidBytes]>,
) -> bool {
    let full_filename = match target.uninstaller_full_filename() {
        Some(f) if !f.is_empty() => f,
        _ => return false,
    };

    let is_path_rooted = crate::infoadders::util::is_path_rooted(full_filename);

    if is_path_rooted && Path::new(full_filename).exists() {
        return true;
    }

    if target.uninstaller_kind == UninstallerType::Msiexec {
        return msi_products
            .map(|products| products.iter().any(|g| *g == target.bundle_provider_key))
            .unwrap_or(false);
    }

    !is_path_rooted
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_datasets_from_blank_line_separated_output() {
        let output = "FullName: A\r\nDisplayName: App A\r\n\r\nFullName: B\r\nDisplayName: App B\r\n";
        let sets = extract_app_data_sets_from_helper_output(output);
        assert_eq!(sets.len(), 2);
        assert_eq!(sets[0].get("FullName").map(String::as_str), Some("A"));
        assert_eq!(sets[1].get("DisplayName").map(String::as_str), Some("App B"));
    }

    #[test]
    fn ignores_empty_leading_blocks_and_lines_without_colon() {
        let output = "\r\n\r\nno colon here\r\nKey: Value: With: Colons\r\n";
        let sets = extract_app_data_sets_from_helper_output(output);
        assert_eq!(sets.len(), 1);
        assert_eq!(
            sets[0].get("Key").map(String::as_str),
            Some("Value: With: Colons")
        );
    }

    #[test]
    fn check_is_valid_requires_uninstaller_filename() {
        let mut entry = ApplicationUninstallerEntry::new();
        assert!(!check_is_valid(&entry, None));
        entry.set_uninstall_string(Some("C:\\missing\\uninst.exe"));
        // Rooted missing file with no MSI kind is invalid.
        assert!(!check_is_valid(&entry, None));
        entry.uninstaller_kind = UninstallerType::Msiexec;
        assert!(!check_is_valid(&entry, None));
        let guid = [1u8; 16];
        let products = [guid];
        entry.bundle_provider_key = guid;
        assert!(check_is_valid(&entry, Some(&products)));
        // A relative uninstaller path is accepted regardless of kind.
        entry.uninstaller_kind = UninstallerType::Unknown;
        entry.set_uninstall_string(Some("uninst.exe"));
        assert!(check_is_valid(&entry, None));
    }
}
