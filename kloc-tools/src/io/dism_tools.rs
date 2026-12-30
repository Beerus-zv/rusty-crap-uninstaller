//! Port of `Klocman.IO.DismTools` (C# `IO/DismTools.cs`).

use std::path::PathBuf;
use std::process::Command;
use std::sync::OnceLock;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

use super::windows_feature_info::WindowsFeatureInfo;
use crate::native::csidl::Csidl;
use crate::tools::windows_tools;

/// C# static readonly `DismFullPath`.
pub fn dism_full_path() -> PathBuf {
    PathBuf::from(windows_tools::get_environment_path(Csidl::System)).join("Dism.exe")
}

/// C# `DismIsAvailable`: cached `File.Exists(DismFullPath)`.
pub fn dism_is_available() -> bool {
    static CACHE: OnceLock<bool> = OnceLock::new();
    *CACHE.get_or_init(|| dism_full_path().exists())
}

#[cfg(windows)]
fn decode_cp850(bytes: &[u8]) -> String {
    use windows::Win32::Globalization::{MultiByteToWideChar, MULTI_BYTE_TO_WIDE_CHAR_FLAGS};
    if bytes.is_empty() {
        return String::new();
    }
    // SAFETY: input is a valid byte slice; first call sizes the output buffer.
    let needed = unsafe { MultiByteToWideChar(850, MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0), bytes, None) };
    if needed <= 0 {
        return String::from_utf8_lossy(bytes).to_string();
    }
    let mut buf = vec![0u16; needed as usize];
    // SAFETY: buf has capacity for exactly `needed` UTF-16 code units.
    let written = unsafe { MultiByteToWideChar(850, MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0), bytes, Some(&mut buf)) };
    if written <= 0 {
        return String::from_utf8_lossy(bytes).to_string();
    }
    buf.truncate(written as usize);
    String::from_utf16_lossy(&buf)
}

#[cfg(not(windows))]
fn decode_cp850(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).to_string()
}

fn run_dism_command(command: &str) -> Result<String, String> {
    let exe = dism_full_path();
    let output = Command::new(&exe)
        .raw_arg(command)
        .output()
        .map_err(|e| format!("Dism failed to start: {e}"))?;
    let decoded = decode_cp850(&output.stdout);
    if !output.status.success() {
        let code = output.status.code().unwrap_or(-1);
        let code_str = code.to_string();
        let tail = match decoded.find(&code_str) {
            Some(index) if index > 0 => decoded[index + code_str.len()..].trim().to_string(),
            _ => decoded.clone(),
        };
        return Err(format!("Dism returned error code {code_str}: {tail}"));
    }
    Ok(decoded)
}

fn split_lines(output: &str) -> impl Iterator<Item = &str> {
    // StringTools.NewLineChars = \r\n, \r, \n, RemoveEmptyEntries
    output
        .split(['\r', '\n'])
        .filter(|s| !s.is_empty())
}

/// `DismTools.GetWindowsFeatures`: list of (featureName, enabled).
pub fn get_windows_features() -> Result<Vec<(String, bool)>, String> {
    let output = run_dism_command("/english /format:list /online /get-features")?;
    let mut results = Vec::new();
    let mut stored_feature_name: Option<String> = None;
    for line in split_lines(&output) {
        if line.starts_with("Feature Name") {
            let colon = line.find(':').map(|i| i + 1).unwrap_or(line.len());
            // C# `line.Substring(line.IndexOf(':') + 2)`; IndexOf is -1 when
            // absent, giving +1 -> Substring(0) is impossible (negative throws).
            let start = if colon == line.len() {
                return Err("Dism output has invalid format".to_string());
            } else {
                colon + 1
            };
            stored_feature_name = Some(line.get(start..).unwrap_or("").to_string());
        } else if line.starts_with("State") {
            let Some(name) = stored_feature_name.take() else {
                return Err("Dism output has invalid format".to_string());
            };
            let colon = line.find(':').map(|i| i + 1).unwrap_or(line.len());
            let is_enabled = line
                .get(colon..)
                .unwrap_or("")
                .trim_start()
                .eq_ignore_ascii_case("Enabled");
            results.push((name, is_enabled));
        }
    }
    Ok(results)
}

/// `DismTools.GetFeatureInfo`.
pub fn get_feature_info(feature_name: &str) -> Result<Option<WindowsFeatureInfo>, String> {
    let output = run_dism_command(&format!(
        "/english /format:list /online /get-featureinfo /featurename=\"{feature_name}\""
    ))?;
    Ok(from_dism_output(&output))
}

/// `DismTools.GetDismUninstallString`.
pub fn get_dism_uninstall_string(feature_name: &str, silent: bool) -> String {
    format!(
        "Dism.exe /norestart {}/online /disable-feature /featurename=\"{}\"",
        if silent { "/quiet " } else { "" },
        feature_name
    )
}

fn from_dism_output(output: &str) -> Option<WindowsFeatureInfo> {
    let mut result = WindowsFeatureInfo::new();
    for line in split_lines(output) {
        let Some(colon_index) = line.find(':') else {
            continue;
        };
        let data = line[colon_index + 1..].trim_start().to_string();
        if line.starts_with("Feature Name") {
            result.feature_name = data;
        } else if line.starts_with("State") {
            result.enabled = data.eq_ignore_ascii_case("Enabled");
        } else if line.starts_with("Display Name") {
            result.display_name = data;
        } else if line.starts_with("Restart Required") {
            result.restart_required = data;
        } else if line.starts_with("Description") {
            result.description = Some(data);
        }
    }
    if result.feature_name.is_empty() {
        None
    } else {
        Some(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uninstall_string_matches_format() {
        assert_eq!(
            get_dism_uninstall_string("NetFx3", false),
            "Dism.exe /norestart /online /disable-feature /featurename=\"NetFx3\""
        );
        assert_eq!(
            get_dism_uninstall_string("NetFx3", true),
            "Dism.exe /norestart /quiet /online /disable-feature /featurename=\"NetFx3\""
        );
    }

    #[test]
    fn full_path_ends_with_dism() {
        assert_eq!(
            dism_full_path().file_name().unwrap().to_string_lossy(),
            "Dism.exe"
        );
    }

    #[test]
    fn parse_output() {
        let output = "Feature Name : NetFx3\r\nState : Disabled\r\nDisplay Name : .NET Framework 3.5\r\nRestart Required : Possible\r\nDescription : Some text\r\n";
        let info = from_dism_output(output).unwrap();
        assert_eq!(info.feature_name, "NetFx3");
        assert!(!info.enabled);
        assert_eq!(info.display_name, ".NET Framework 3.5");
        assert_eq!(info.restart_required, "Possible");
        assert_eq!(info.description.as_deref(), Some("Some text"));
        assert!(from_dism_output("State : Enabled").is_none());
    }
}
