//! Port of `Klocman.IO.WindowsFeatureInfo` (C# `IO/WindowsFeatureInfo.cs`).

/// C# `Klocman.IO.WindowsFeatureInfo`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WindowsFeatureInfo {
    pub feature_name: String,
    pub display_name: String,
    /// Null in C# when WMI never assigns it (WmiQueries only reads Caption/InstallState/Name).
    pub description: Option<String>,
    pub restart_required: String,
    pub enabled: bool,
    pub custom_properties: Vec<(String, String)>,
}

impl WindowsFeatureInfo {
    pub fn new() -> Self {
        Self::default()
    }
}
