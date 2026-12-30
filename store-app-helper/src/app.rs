//! Port of `StoreAppHelper.App` (`App.cs`).

use helper_tools::{ConsoleProperties, ConsoleValue};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct App {
    full_name: String,
    display_name: Option<String>,
    publisher_display_name: String,
    logo: Option<String>,
    installed_location: String,
    is_protected: bool,
}

impl App {
    pub fn new(
        full_name: String,
        display_name: Option<String>,
        publisher_display_name: String,
        logo: Option<String>,
        installed_location: String,
        is_protected: bool,
    ) -> Self {
        Self {
            full_name,
            display_name,
            publisher_display_name,
            logo,
            installed_location,
            is_protected,
        }
    }

}

fn opt_string(value: &Option<String>) -> ConsoleValue {
    match value {
        Some(s) => ConsoleValue::String(s.clone()),
        None => ConsoleValue::Null,
    }
}

impl ConsoleProperties for App {
    /// Property order matches the C# auto-property declaration order, which is
    /// what reflection returned to `HelperTools.ObjectToConsoleOutput`.
    fn console_properties(&self) -> Vec<(String, ConsoleValue)> {
        vec![
            ("FullName".to_string(), ConsoleValue::String(self.full_name.clone())),
            ("DisplayName".to_string(), opt_string(&self.display_name)),
            (
                "PublisherDisplayName".to_string(),
                ConsoleValue::String(self.publisher_display_name.clone()),
            ),
            ("Logo".to_string(), opt_string(&self.logo)),
            (
                "InstalledLocation".to_string(),
                ConsoleValue::String(self.installed_location.clone()),
            ),
            ("IsProtected".to_string(), ConsoleValue::Bool(self.is_protected)),
        ]
    }
}
