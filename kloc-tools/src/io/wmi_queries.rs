//! Port of `Klocman.IO.WmiQueries` (C# `IO/WmiQueries.cs`).

use super::windows_feature_info::WindowsFeatureInfo;
use crate::native::wmi::{query, WmiValue};

/// `WmiQueries.GetWindowsFeatures` — `select * from Win32_OptionalFeature`.
///
/// C# never sets `FeatureName` when the InstallState is neither 1 nor 2 (the
/// loop breaks with FeatureName=null), so those rows are skipped.
pub fn get_windows_features() -> Result<Vec<WindowsFeatureInfo>, String> {
    let rows = query(
        "ROOT\\CIMV2",
        "select * from Win32_OptionalFeature",
        &["Caption", "InstallState", "Name"],
    )?;
    let mut features = Vec::new();
    for row in rows {
        let mut feature = WindowsFeatureInfo::new();
        if let Some(WmiValue::Str(s)) = row.get("Caption") {
            feature.display_name = s.clone();
        }
        let mut valid = true;
        if let Some(state) = row.get("InstallState") {
            match state {
                WmiValue::UInt(2) => feature.enabled = false,
                WmiValue::UInt(1) => feature.enabled = true,
                _ => valid = false,
            }
        }
        if let Some(WmiValue::Str(s)) = row.get("Name") {
            feature.feature_name = s.clone();
        }
        if !valid || feature.feature_name.is_empty() {
            continue;
        }
        features.push(feature);
    }
    Ok(features)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn optional_features_smoke() {
        // WMI should be reachable on Windows; if it fails, the call returns
        // an error rather than panicking.
        // WMI is reachable on Windows; every row returned has a name.
        if let Ok(list) = get_windows_features() {
            for f in list {
                assert!(!f.feature_name.is_empty());
            }
        }
    }
}
