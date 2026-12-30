//! Port of `Functions/Tools/UpdateGrabber.cs`.

use kloc_tools::tools::windows_tools::{self, Version};

pub const LATEST_RELEASE_URL: &str =
    "https://github.com/Klocman/Bulk-Crap-Uninstaller/releases/latest";

pub const ASSEMBLY_VERSION: Version = (6, 3, 0, 0);

/// `UpdateGrabber.CheckLatestVersion`: follows the release redirect and parses
/// the tag from the final path segment.
pub fn check_latest_version() -> Option<Version> {
    let url = crate::http::resolve_final_url(LATEST_RELEASE_URL).ok()??;
    latest_version_from_url(&url)
}

/// Pure helper splitting the tag off a release URL.
pub fn latest_version_from_url(url: &str) -> Option<Version> {
    let i = url.rfind('/')?;
    let tag = url[i..].trim_start_matches(['/', 'v']);
    windows_tools::parse_version(tag)
}

/// `System.Version` comparison: `-1` components compare lower than any
/// specified component.
pub fn version_cmp(a: Version, b: Version) -> std::cmp::Ordering {
    let cmp_part = |x: i32, y: i32| -> std::cmp::Ordering {
        if x == y {
            std::cmp::Ordering::Equal
        } else if x < 0 {
            std::cmp::Ordering::Less
        } else if y < 0 {
            std::cmp::Ordering::Greater
        } else {
            x.cmp(&y)
        }
    };
    let a_parts = [a.0, a.1, a.2, a.3];
    let b_parts = [b.0, b.1, b.2, b.3];
    for (x, y) in a_parts.iter().zip(b_parts.iter()) {
        match cmp_part(*x, *y) {
            std::cmp::Ordering::Equal => {}
            other => return other,
        }
    }
    std::cmp::Ordering::Equal
}

pub fn version_gt(a: Version, b: Version) -> bool {
    version_cmp(a, b) == std::cmp::Ordering::Greater
}

/// `System.Version.ToString`: omits trailing unspecified (`-1`) components.
pub fn version_to_string(v: Version) -> String {
    let mut parts = vec![v.0, v.1];
    if v.2 >= 0 {
        parts.push(v.2);
        if v.3 >= 0 {
            parts.push(v.3);
        }
    }
    parts
        .iter()
        .map(|p| p.to_string())
        .collect::<Vec<_>>()
        .join(".")
}

/// `UpdateGrabber.IsUpdateAvailable`. Returns `None` on network failure.
pub fn is_update_available(current_version: Version) -> Option<(bool, Option<Version>)> {
    let latest = check_latest_version();
    match latest {
        None => {
            println!("Failed to check for new versions: Failed to get version from URL");
            None
        }
        Some(latest) => {
            if version_gt(latest, current_version) {
                println!("A new version is available: {}", version_to_string(latest));
                Some((true, Some(latest)))
            } else {
                println!("The current version is the latest");
                Some((false, None))
            }
        }
    }
}

/// `UpdateGrabber.AutoUpdate` gate.
pub fn auto_update_enabled() -> bool {
    windows_tools::is_network_available_default()
}

/// `UpdateGrabber.AskAndBeginUpdate` URL opener hook. Returns the release URL
/// when the caller confirmed the prompt.
pub fn release_url_if_confirmed(confirmed: bool) -> Option<&'static str> {
    if confirmed {
        Some(LATEST_RELEASE_URL)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_tags_variants() {
        assert_eq!(
            latest_version_from_url(
                "https://github.com/Klocman/Bulk-Crap-Uninstaller/releases/tag/v6.3.1"
            )
            .map(version_to_string),
            Some("6.3.1".to_string())
        );
        assert_eq!(
            latest_version_from_url(
                "https://github.com/Klocman/Bulk-Crap-Uninstaller/releases/v4.1"
            )
            .map(version_to_string),
            Some("4.1".to_string())
        );
        assert_eq!(latest_version_from_url("not a url"), None);
    }

    #[test]
    fn version_compare() {
        let a = windows_tools::parse_version("6.3.1").unwrap();
        let b = windows_tools::parse_version("6.3.0").unwrap();
        assert!(version_gt(a, b));
        assert!(!version_gt(b, a));
        let c = windows_tools::parse_version("6.3").unwrap();
        assert!(version_gt(a, c));
        assert!(!version_gt(c, a));
        assert_eq!(version_to_string(c), "6.3");
    }
}
