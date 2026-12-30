//! Port of `WebBrowserMarker.cs`.

use app_model::entry::ApplicationUninstallerEntry;
use kloc_tools::tools::path_tools;
use kloc_tools::tools::windows_tools;

use super::{IMissingInfoAdder, InfoAdderPriority};

fn browser_executables() -> &'static Vec<String> {
    static BROWSERS: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    BROWSERS.get_or_init(windows_tools::get_installed_web_browsers)
}

pub struct WebBrowserMarker;

impl IMissingInfoAdder for WebBrowserMarker {
    fn add_missing_information(&self, target: &mut ApplicationUninstallerEntry) {
        let Some(sorted) = &target.sorted_executables else {
            return;
        };
        if sorted.is_empty() {
            return;
        }
        let browsers = browser_executables();
        target.is_web_browser = sorted
            .iter()
            .any(|x| browsers.iter().any(|y| path_tools::paths_equal(x, y)));
    }

    fn required_value_names(&self) -> &'static [&'static str] {
        &["SortedExecutables"]
    }
    fn requires_all_values(&self) -> bool {
        true
    }
    fn always_run(&self) -> bool {
        false
    }
    fn can_produce_value_names(&self) -> &'static [&'static str] {
        &["IsWebBrowser"]
    }
    fn priority(&self) -> InfoAdderPriority {
        InfoAdderPriority::RunLast
    }
}
