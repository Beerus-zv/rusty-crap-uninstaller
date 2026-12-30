//! Port of `OculusHelper.OculusApp` (`OculusApp.cs`).

use helper_tools::{ConsoleProperties, ConsoleValue};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OculusApp {
    pub canonical_name: String,
    pub version: Option<String>,
    pub is_core: bool,
    pub install_location: String,
    pub launch_file: Option<String>,
}

fn opt_string(value: &Option<String>) -> ConsoleValue {
    match value {
        Some(s) => ConsoleValue::String(s.clone()),
        None => ConsoleValue::Null,
    }
}

impl ConsoleProperties for OculusApp {
    /// Order matches the C# auto-property declaration order.
    fn console_properties(&self) -> Vec<(String, ConsoleValue)> {
        vec![
            (
                "CanonicalName".to_string(),
                ConsoleValue::String(self.canonical_name.clone()),
            ),
            ("Version".to_string(), opt_string(&self.version)),
            ("IsCore".to_string(), ConsoleValue::Bool(self.is_core)),
            (
                "InstallLocation".to_string(),
                ConsoleValue::String(self.install_location.clone()),
            ),
            ("LaunchFile".to_string(), opt_string(&self.launch_file)),
        ]
    }
}
