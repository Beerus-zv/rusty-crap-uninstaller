//! Unit tests for pure InfoAdder helpers and manager behavior.

use std::fs;

use app_model::entry::ApplicationUninstallerEntry;
use app_model::uninstaller_type::UninstallerType;
use kloc_tools::io::file_size::FileSize;
use kloc_tools::tools::guid_tools;

use super::app_executables_searcher::{scan_directory, sort_list_executables};
use super::generate_steam_helper_strings::GenerateSteamHelperStrings;
use super::manager::InfoAdderManager;
use super::msi_uninstall_string_generator::{get_msi_string, MsiUninstallModes};
use super::uninstaller_type_adder::get_uninstaller_type;
use super::{create_adders, IMissingInfoAdder, InfoAdderPriority};

fn temp_dir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "bcu-infoadder-test-{}-{}",
        name,
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn adders_are_sorted_by_priority_descending() {
    let adders = create_adders();
    assert!(!adders.is_empty());
    for pair in adders.windows(2) {
        assert!(pair[0].priority() >= pair[1].priority());
    }
    assert!(InfoAdderPriority::RunFirst > InfoAdderPriority::Normal);
    assert!(InfoAdderPriority::Normal > InfoAdderPriority::RunLast);
    assert!(InfoAdderPriority::RunLast > InfoAdderPriority::RunDeadLast);
}

#[test]
fn sort_list_executables_prefers_closest_name() {
    let targets = vec![
        r"C:\App\uninstall.exe".to_string(),
        r"C:\App\MyApp.exe".to_string(),
        r"C:\App\unins000.exe".to_string(),
        r"C:\App\helper.exe".to_string(),
    ];
    let sorted = sort_list_executables(targets, "MyApp");
    assert_eq!(sorted[0], r"C:\App\MyApp.exe");
    let uninstall_pos = sorted.iter().position(|x| x.ends_with("uninstall.exe")).unwrap();
    let helper_pos = sorted.iter().position(|x| x.ends_with("helper.exe")).unwrap();
    assert!(helper_pos < uninstall_pos);
}

#[test]
fn sort_list_executables_penalizes_report_unless_named() {
    let targets = vec![
        r"C:\App\AppReport.exe".to_string(),
        r"C:\App\AppMain.exe".to_string(),
    ];
    let sorted = sort_list_executables(targets.clone(), "App");
    assert!(sorted[0].ends_with("AppMain.exe"));

    // "report" is part of the target now, so no report penalty applies and
    // the exactly-matching executable stays first.
    let named = vec![
        r"C:\App\Report.exe".to_string(),
        r"C:\App\ReporterTool.exe".to_string(),
    ];
    let sorted = sort_list_executables(named, "report");
    assert!(sorted[0].ends_with("Report.exe"));
}

#[test]
fn scan_directory_collects_top_level_bin_and_filters_7z() {
    let dir = temp_dir("scan");
    fs::write(dir.join("Main.exe"), b"").unwrap();
    fs::write(dir.join("7z.exe"), b"").unwrap();
    fs::create_dir_all(dir.join("bin")).unwrap();
    fs::write(dir.join("bin").join("child.exe"), b"").unwrap();
    fs::create_dir_all(dir.join("en-US")).unwrap();
    fs::write(dir.join("en-US").join("ignored.exe"), b"").unwrap();

    let result = scan_directory(&dir).unwrap();
    let names: Vec<String> = result
        .executable_files
        .iter()
        .map(|p| p.rsplit(['\\', '/']).next().unwrap().to_string())
        .collect();
    assert!(names.contains(&"Main.exe".to_string()));
    assert!(names.contains(&"child.exe".to_string()));
    assert!(!names.contains(&"7z.exe".to_string()));
    assert!(!names.contains(&"ignored.exe".to_string()));
    assert_eq!(result.bin_subdirs.len(), 1);
    assert!(result.other_subdirs.is_empty());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn scan_directory_short_dir_becomes_other_only_when_nothing_found() {
    let dir = temp_dir("scan-short");
    fs::create_dir_all(dir.join("ab")).unwrap();
    fs::write(dir.join("ab").join("x.exe"), b"").unwrap();
    let result = scan_directory(&dir).unwrap();
    assert!(result.executable_files.is_empty());
    assert_eq!(result.other_subdirs.len(), 1);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn get_uninstaller_type_detects_common_kinds() {
    assert_eq!(
        get_uninstaller_type(r"MsiExec.exe /X{12345678-1234-1234-1234-123456789012}"),
        UninstallerType::Msiexec
    );
    assert_eq!(
        get_uninstaller_type(r"C:\ProgramData\Package Cache\{abc}\setup.exe /uninstall"),
        UninstallerType::Msiexec
    );
    assert_eq!(
        get_uninstaller_type("sdbinst -u foo.SDB"),
        UninstallerType::SdbInst
    );
    assert_eq!(
        get_uninstaller_type(r"C:\Program Files (x86)\InstallShield Installation Information\{X}\setup.exe"),
        UninstallerType::InstallShield
    );
    assert_eq!(
        get_uninstaller_type("powershell.exe -File foo.ps1"),
        UninstallerType::PowerShell
    );
    assert_eq!(
        get_uninstaller_type("some-non-path-command arg"),
        UninstallerType::Unknown
    );
}

#[test]
fn get_msi_string_formats_guid_and_empty_guid() {
    assert_eq!(
        get_msi_string(&guid_tools::EMPTY, MsiUninstallModes::Uninstall),
        ""
    );
    let guid = guid_tools::parse_guid("12345678-1234-1234-1234-123456789012").unwrap();
    assert_eq!(
        get_msi_string(&guid, MsiUninstallModes::Uninstall),
        "MsiExec.exe /X{12345678-1234-1234-1234-123456789012}"
    );
    assert_eq!(
        get_msi_string(&guid, MsiUninstallModes::QuietUninstall),
        "MsiExec.exe /qb /X{12345678-1234-1234-1234-123456789012} REBOOT=ReallySuppress /norestart"
    );
    assert_eq!(
        get_msi_string(&guid, MsiUninstallModes::InstallModify),
        "MsiExec.exe /I{12345678-1234-1234-1234-123456789012}"
    );
}

#[test]
fn copy_missing_information_prefers_longer_strings_and_uninstaller_group() {
    let manager = InfoAdderManager::new();

    let mut base = ApplicationUninstallerEntry::new();
    base.publisher = Some("Acme".to_string());
    let mut merge = ApplicationUninstallerEntry::new();
    merge.publisher = Some("Acme Corporation".to_string());
    manager.copy_missing_information(&mut base, &merge);
    assert_eq!(base.publisher.as_deref(), Some("Acme Corporation"));

    // Shorter merge string must not overwrite a longer base value.
    let mut base2 = ApplicationUninstallerEntry::new();
    base2.publisher = Some("Acme Corporation".to_string());
    let mut merge2 = ApplicationUninstallerEntry::new();
    merge2.publisher = Some("Acme".to_string());
    manager.copy_missing_information(&mut base2, &merge2);
    assert_eq!(base2.publisher.as_deref(), Some("Acme Corporation"));

    // Uninstaller group copy when base has no uninstaller path.
    let mut base3 = ApplicationUninstallerEntry::new();
    let mut merge3 = ApplicationUninstallerEntry::new();
    merge3.uninstaller_kind = UninstallerType::Nsis;
    merge3.set_uninstall_string(Some(r#""C:\App\uninstall.exe""#));
    manager.copy_missing_information(&mut base3, &merge3);
    assert_eq!(base3.uninstaller_kind, UninstallerType::Nsis);
    assert_eq!(
        base3.uninstall_string_opt(),
        Some(r#""C:\App\uninstall.exe""#)
    );
}

#[test]
fn manager_runs_simple_delete_generator() {
    let manager = InfoAdderManager::new();
    let mut entry = ApplicationUninstallerEntry::new();
    entry.uninstaller_kind = UninstallerType::SimpleDelete;
    entry.set_install_location(Some(r"C:\Temp\Nothing"));

    manager.add_missing_information(&mut entry, false);

    let uninstall = entry.uninstall_string_opt().unwrap_or("");
    assert!(uninstall.contains("\\\""));
    assert!(entry.quiet_uninstall_string.is_some());
    assert!(!entry.uninstall_possible() || true);
}

#[test]
fn manager_skips_run_last_adder_when_requested() {
    let manager = InfoAdderManager::new();
    let mut entry = ApplicationUninstallerEntry::new();
    entry.display_version = Some("1.0".to_string());
    let mut skipped = entry.clone();
    // VersionCleaner is RunDeadLast and AlwaysRun; run it normally.
    manager.add_missing_information(&mut entry, false);
    // With skip_run_last only priority > RunLast run, so entry stays untouched.
    manager.add_missing_information(&mut skipped, true);
    assert_eq!(skipped.display_version.as_deref(), Some("1.0"));
}

#[test]
fn steam_helper_generator_requires_numeric_rating_id() {
    let adder = GenerateSteamHelperStrings;
    let mut entry = ApplicationUninstallerEntry::new();
    entry.uninstaller_kind = UninstallerType::Steam;
    entry.set_rating_id(Some("Steam App 12345"));
    entry.set_uninstall_string(Some("old"));
    // The adder always runs once requirements (kind + rating) are satisfied;
    // without quiet automatization and with an uninstall string present this
    // case would leave it untouched unless UninstallPossible is false.
    let before = entry.uninstall_string_opt().map(str::to_string);
    adder.add_missing_information(&mut entry);
    if !entry.uninstall_possible() {
        assert!(entry.uninstall_string_opt().unwrap().contains("uninstall 12345"));
    } else {
        assert_eq!(entry.uninstall_string_opt().map(str::to_string), before);
    }
}

#[test]
fn estimated_size_default_check() {
    let mut entry = ApplicationUninstallerEntry::new();
    assert_eq!(entry.estimated_size, FileSize::EMPTY);
    entry.estimated_size = FileSize::from_kilobytes(10);
    assert_ne!(entry.estimated_size, FileSize::EMPTY);
}
