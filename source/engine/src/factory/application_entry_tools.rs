//! Port of `UninstallTools/Factory/ApplicationEntryTools.cs`.
//!
//! The pure logic lives in `app_model::entry_tools`; this module re-exports it
//! under the factory namespace, matching the C# type location.

pub use app_model::entry_tools::{
    are_entries_related, are_entries_related_with_minimum, cleanup_display_version,
    extract_directory_name, extract_full_filename, path_points_to_msi_exec,
};

/// `ApplicationEntryTools.AddScore(ref int score, ...)`.
pub fn add_score(
    score: &mut i32,
    fail_score: i32,
    unsure_score: i32,
    success_score: i32,
    test_result: Option<bool>,
) {
    match test_result {
        None => *score += unsure_score,
        Some(true) => *score += success_score,
        Some(false) => *score += fail_score,
    }
}
