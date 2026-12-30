//! Port of `UninstallTools/Factory/ApplicationEntryTools.cs`.

use kloc_tools::extensions::string_ext::Comparison;
use kloc_tools::sift4;
use kloc_tools::tools::{path_tools, process_tools};

use crate::date_time::DateTimeValue;
use crate::entry::ApplicationUninstallerEntry;
use kloc_tools::tools::machine_type::MachineType;

/// C# `ApplicationEntryTools.AreEntriesRelated(baseEntry, otherEntry, minimumScore)`.
pub fn are_entries_related_with_minimum(
    base_entry: &ApplicationUninstallerEntry,
    other_entry: &ApplicationUninstallerEntry,
    minimum_score: i32,
) -> bool {
    are_entries_related(base_entry, other_entry) > minimum_score
}

fn str_or_empty(s: &str) -> &str {
    s
}

/// C# `ApplicationEntryTools.AreEntriesRelated(baseEntry, otherEntry)`.
pub fn are_entries_related(
    base_entry: &ApplicationUninstallerEntry,
    other_entry: &ApplicationUninstallerEntry,
) -> i32 {
    let base_install = base_entry.install_location();
    let other_install = other_entry.install_location();
    if path_tools::paths_equal(
        base_install.unwrap_or(""),
        other_install.unwrap_or(""),
    ) {
        return 100;
    }

    let base_uninstall = base_entry.uninstall_string();
    if !base_uninstall.is_empty() {
        let other_uninstall = other_entry.uninstall_string();
        if path_tools::paths_equal(base_uninstall, other_uninstall) {
            return 100;
        }
        if other_entry.is_orphaned
            && !other_install.unwrap_or("").is_empty()
            && contains_ignore_case(base_uninstall, other_install.unwrap_or(""))
        {
            return 100;
        }
    }

    if other_entry.is_orphaned
        && !base_entry.uninstaller_location().unwrap_or("").is_empty()
        && !other_install.unwrap_or("").is_empty()
        && starts_with_ignore_case(
            base_entry.uninstaller_location().unwrap_or(""),
            other_install.unwrap_or(""),
        )
    {
        return 100;
    }

    let mut score: i32 = 0;

    let base_rating = base_entry.rating_id_ref();
    let other_rating = other_entry.rating_id_ref();
    if base_rating.is_some_and(|s| !s.is_empty())
        && other_rating.is_some_and(|s| !s.is_empty())
    {
        add_score(
            &mut score,
            -5,
            0,
            10,
            Some(base_rating == other_rating),
        );
    }

    if !base_install.unwrap_or("").is_empty() && !other_install.unwrap_or("").is_empty() {
        add_score(
            &mut score,
            -8,
            0,
            -3,
            Some(contains_ignore_case(
                base_install.unwrap_or(""),
                other_install.unwrap_or(""),
            )),
        );
    }

    let arch_test = if base_entry.is64_bit != MachineType::Unknown
        && other_entry.is64_bit != MachineType::Unknown
    {
        Some(base_entry.is64_bit == other_entry.is64_bit)
    } else {
        None
    };
    add_score(&mut score, -5, 0, 3, arch_test);
    add_score(
        &mut score,
        -3,
        -1,
        5,
        compare_dates(base_entry.install_date, other_entry.install_date),
    );

    add_score(
        &mut score,
        -2,
        0,
        5,
        compare_strings(
            base_entry.display_version.as_deref(),
            other_entry.display_version.as_deref(),
            true,
        ),
    );
    add_score(
        &mut score,
        -5,
        0,
        5,
        compare_strings(base_entry.publisher.as_deref(), other_entry.publisher.as_deref(), false),
    );

    if base_install.unwrap_or("").is_empty()
        && !base_entry.install_source().unwrap_or("").is_empty()
        && !other_install.unwrap_or("").is_empty()
        && other_install.unwrap_or("").len() >= 5
    {
        add_score(
            &mut score,
            0,
            0,
            5,
            Some(contains_ignore_case(
                base_entry.install_source().unwrap_or(""),
                other_install.unwrap_or(""),
            )),
        );
    }

    let base_name = base_entry.display_name_ref();
    let other_name = other_entry.display_name_ref();
    let name_similarity = compare_strings(Some(base_name), Some(other_name), false);
    add_score(&mut score, -5, -2, 8, name_similarity);
    let mut base_trimmed: Option<String> = None;
    if !matches!(name_similarity, Some(true)) {
        let bt = base_entry.display_name_trimmed();
        let other_trimmed = other_entry.display_name_trimmed();
        let trimmed_similarity = compare_strings(Some(&bt), Some(&other_trimmed), false);
        add_score(&mut score, -5, -2, 8, trimmed_similarity);
        base_trimmed = Some(bt);
    }

    if let Some(other_install) = other_install {
        if !other_install.is_empty() {
            let bt = base_trimmed.unwrap_or_else(|| base_entry.display_name_trimmed());
            let left: &str = if bt.chars().count() < 5 {
                base_name
            } else {
                &bt
            };
            let right = path_tools::get_name(other_install);
            add_score(&mut score, -2, -2, 5, compare_strings(Some(left), Some(&right), false));
        }
    }

    let _ = str_or_empty;
    score
}

fn contains_ignore_case(haystack: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return true;
    }
    if haystack.is_ascii() && needle.is_ascii() {
        let hay = haystack.as_bytes();
        let ndl = needle.as_bytes();
        if ndl.len() > hay.len() {
            return false;
        }
        let first = ndl[0].to_ascii_lowercase();
        let last_start = hay.len() - ndl.len();
        let mut i = 0;
        while i <= last_start {
            if hay[i].to_ascii_lowercase() == first
                && hay[i..i + ndl.len()].eq_ignore_ascii_case(ndl)
            {
                return true;
            }
            i += 1;
        }
        return false;
    }
    haystack.to_lowercase().contains(&needle.to_lowercase())
}

fn starts_with_ignore_case(value: &str, prefix: &str) -> bool {
    if value.is_ascii() && prefix.is_ascii() {
        let val = value.as_bytes();
        let pre = prefix.as_bytes();
        return val.len() >= pre.len() && val[..pre.len()].eq_ignore_ascii_case(pre);
    }
    value
        .to_lowercase()
        .starts_with(&prefix.to_lowercase())
}

/// C# `CompareDates`.
fn compare_dates(a: DateTimeValue, b: DateTimeValue) -> Option<bool> {
    if a.is_min_value() || b.is_min_value() {
        return None;
    }
    let total_hours = a.total_hours_since(b).abs();
    if total_hours > 40.0 {
        return None;
    }
    if total_hours <= 1.0 {
        return Some(true);
    }
    if a.time_of_day_total_seconds() < 1.0 || b.time_of_day_total_seconds() < 1.0 {
        return None;
    }
    Some(total_hours <= 1.0)
}

/// C# `CompareStrings`.
fn compare_strings(a: Option<&str>, b: Option<&str>, relax_match_requirement: bool) -> Option<bool> {
    let length_requirement = if !relax_match_requirement { 5 } else { 4 };
    let (a, b) = match (a, b) {
        (Some(a), Some(b)) => (a, b),
        _ => return None,
    };
    if a.chars().count() < length_requirement || b.chars().count() < length_requirement {
        return None;
    }
    if relax_match_requirement && (a.starts_with(b) || b.starts_with(a)) {
        return Some(true);
    }
    let changes_required = sift4::Sift4::simplest_distance(Some(a), Some(b), 3);
    Some(changes_required == 0 || changes_required < (a.chars().count() / 6) as i32)
}

fn add_score(score: &mut i32, fail_score: i32, unsure_score: i32, success_score: i32, test: Option<bool>) {
    match test {
        None => *score += unsure_score,
        Some(true) => *score += success_score,
        Some(false) => *score += fail_score,
    }
}

/// C# `ApplicationEntryTools.PathPointsToMsiExec`.
pub fn path_points_to_msi_exec(path: Option<&str>) -> bool {
    let Some(path) = path else { return false };
    if path.is_empty() {
        return false;
    }
    kloc_tools::extensions::string_ext::contains_any(
        path,
        &["msiexec ", "msiexec.exe"],
        Comparison::OrdinalIgnoreCase,
    ) || path.to_lowercase().ends_with(".msi")
}

/// C# `ApplicationEntryTools.CleanupDisplayVersion`.
pub fn cleanup_display_version(version: Option<&str>) -> Option<String> {
    version.map(|v| {
        v.replace(", ", ".")
            .replace(". ", ".")
            .replace(',', ".")
            .replace(". ", ".")
            .trim()
            .to_string()
    })
}

/// .NET `Path.GetDirectoryName` (Windows). Returns `None` for roots and empty.
pub(crate) fn get_directory_name(path: &str) -> Option<String> {
    if path.is_empty() || path.contains('\0') {
        return None;
    }
    let mut end = path.len();
    // .NET trims trailing separators except for a drive root.
    while end > 0 && matches!(path.as_bytes()[end - 1], b'\\' | b'/') {
        if end == 3 && path.as_bytes()[1] == b':' {
            break;
        }
        if end == 2 && path.as_bytes()[0] == b'\\' && path.as_bytes()[1] == b'\\' {
            break;
        }
        end -= 1;
    }
    let trimmed = &path[..end];
    let idx = trimmed.rfind(['\\', '/'])?;
    if idx == 0 {
        return None;
    }
    if idx == 2 && trimmed.as_bytes()[1] == b':' {
        // `C:\` itself is a root and has no directory name.
        if trimmed.len() == 3 {
            return None;
        }
        return Some(trimmed[..3].to_string());
    }
    Some(trimmed[..idx].to_string())
}

/// C# `ApplicationEntryTools.ExtractDirectoryName`.
pub fn extract_directory_name(uninstaller_location: Option<&str>) -> Option<String> {
    let location = uninstaller_location?;
    if location.is_empty() {
        return None;
    }
    get_directory_name(location)
}

/// C# `ApplicationEntryTools.ExtractFullFilename`.
pub fn extract_full_filename(uninstall_string: Option<&str>) -> Option<String> {
    let uninstall = uninstall_string?;
    if uninstall.is_empty() {
        return None;
    }
    match process_tools::separate_args_from_command(uninstall) {
        Ok(cmd) => Some(cmd.file_name),
        Err(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn directory_name_handles_roots_and_trailing_seps() {
        assert_eq!(get_directory_name(r"C:\a\b\c.exe").as_deref(), Some(r"C:\a\b"));
        assert_eq!(get_directory_name(r"C:\a\b\").as_deref(), Some(r"C:\a"));
        assert_eq!(get_directory_name(r"C:\a").as_deref(), Some(r"C:\"));
        assert_eq!(get_directory_name(r"C:\"), None);
        assert_eq!(get_directory_name("").as_deref(), None);
    }

    #[test]
    fn cleanup_display_version_matches_replace_chain() {
        assert_eq!(
            cleanup_display_version(Some(" 1, 2. 3,4 ")).as_deref(),
            Some("1.2.3.4")
        );
        assert_eq!(cleanup_display_version(None), None);
    }

    #[test]
    fn orphan_directory_app_merges_into_registered_app() {
        use crate::date_time::DateTimeValue;
        use crate::entry::ApplicationUninstallerEntry;
        use kloc_tools::tools::machine_type::MachineType;
        let mut base = ApplicationUninstallerEntry::new();
        base.set_raw_display_name(Some("NVIDIA App 11.0.9.603"));
        base.set_install_location(Some(r"C:\Program Files\NVIDIA Corporation\Installer2\Display.NvApp.{C7F6E6CD-90A6-4943-A705-AA4DC69AB853}"));
        base.display_version = Some("11.0.9.603".into());
        base.publisher = Some("NVIDIA Corporation".into());
        base.is64_bit = MachineType::X64;
        base.install_date = DateTimeValue::from_ticks(639332352000000000);
        let mut other = ApplicationUninstallerEntry::new();
        other.set_raw_display_name(Some("NVIDIA App"));
        other.set_install_location(Some(r"C:\Program Files\NVIDIA Corporation\NVIDIA App"));
        other.publisher = Some("NVIDIA Corporation".into());
        other.is64_bit = MachineType::X64;
        other.is_orphaned = true;
        other.install_date = DateTimeValue::from_ticks(639323423640000000);
        assert!(are_entries_related(&base, &other) > 0);
    }

    #[test]
    fn msi_exec_detection() {
        assert!(path_points_to_msi_exec(Some(r"C:\Windows\System32\msiexec.exe /i foo")));
        assert!(path_points_to_msi_exec(Some("package.MSI")));
        assert!(!path_points_to_msi_exec(Some(r"C:\app\uninst.exe")));
        assert!(!path_points_to_msi_exec(None));
    }
}
