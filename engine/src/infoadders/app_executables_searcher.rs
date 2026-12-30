//! Port of `AppExecutablesSearcher.cs`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use app_model::entry::ApplicationUninstallerEntry;
use kloc_tools::sift4;

use super::util::{full_path, get_file_name, starts_with_ignore_case};
use super::{IMissingInfoAdder, InfoAdderPriority};

/// Directory scan results reused across entries that share an install
/// location during one scan. Cleared when a new scan starts.
fn scan_cache() -> &'static Mutex<HashMap<String, ScanDirectoryResult>> {
    static CACHE: std::sync::OnceLock<Mutex<HashMap<String, ScanDirectoryResult>>> =
        std::sync::OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn clear_scan_cache() {
    if let Ok(mut guard) = scan_cache().lock() {
        guard.clear();
    }
}

fn cache_key(directory: &Path) -> String {
    directory.to_string_lossy().trim().to_lowercase()
}

pub struct AppExecutablesSearcher;

/// `ScanDirectoryResult`.
#[derive(Debug, Default, Clone)]
pub struct ScanDirectoryResult {
    pub executable_files: Vec<String>,
    pub bin_subdirs: Vec<String>,
    pub other_subdirs: Vec<String>,
}

pub(crate) fn binary_directory_names() -> &'static Vec<String> {
    use std::sync::OnceLock;
    static NAMES: OnceLock<Vec<String>> = OnceLock::new();
    NAMES.get_or_init(|| {
        let mut postfixes = vec![
            "arm64", "aarch64", "32", "64", "x32", "x64", "x86", "x86-64", "ia32", "ia64",
            "ia-32", "ia-64",
        ]
        .into_iter()
        .map(str::to_string)
        .collect::<Vec<_>>();
        let connectors = ["-", "_", " ", "."];
        let connector_postfixes: Vec<String> = connectors
            .iter()
            .flat_map(|c| {
                postfixes
                    .clone()
                    .into_iter()
                    .map(move |p| format!("{c}{p}"))
            })
            .collect();
        postfixes.extend(connector_postfixes);
        let prefixes = [
            "bin", "binaries", "program", "client", "app", "application", "win", "win7", "win8",
            "win81", "win10",
        ];

        let mut names: Vec<String> = Vec::new();
        names.extend(prefixes.iter().map(|s| s.to_string()));
        names.extend(postfixes.iter().cloned());
        for pr in prefixes {
            for po in &postfixes {
                names.push(format!("{pr}{po}"));
            }
        }
        names
    })
}

impl IMissingInfoAdder for AppExecutablesSearcher {
    fn add_missing_information(&self, target: &mut ApplicationUninstallerEntry) {
        let Some(install_location) = target.install_location().map(str::to_string) else {
            return;
        };
        if !Path::new(&install_location).is_dir() {
            return;
        }

        let trimmed_disp_name = target.display_name_trimmed();

        match scan_directory(Path::new(&install_location)) {
            Ok(results) => {
                let sorted =
                    sort_list_executables(results.executable_files, &trimmed_disp_name);
                target.sorted_executables = Some(sorted);
            }
            Err(_) => {
                // IOException / UnauthorizedAccessException: leave target untouched.
            }
        }
    }

    fn required_value_names(&self) -> &'static [&'static str] {
        &["InstallLocation"]
    }
    fn requires_all_values(&self) -> bool {
        true
    }
    fn always_run(&self) -> bool {
        false
    }
    fn can_produce_value_names(&self) -> &'static [&'static str] {
        &["SortedExecutables"]
    }
    fn priority(&self) -> InfoAdderPriority {
        InfoAdderPriority::RunFirst
    }
}

fn ends_with_exe_ignore_case(name: &str) -> bool {
    let bytes = name.as_bytes();
    bytes.len() >= 4 && bytes[bytes.len() - 4..].eq_ignore_ascii_case(b".exe")
}

/// True when the entry is a directory, following symlinks like `Path::is_dir`
/// while avoiding the extra metadata call for plain entries.
fn entry_is_dir(entry: &std::fs::DirEntry) -> bool {
    match entry.file_type() {
        Ok(ft) if ft.is_dir() => true,
        Ok(ft) if ft.is_symlink() => entry.path().is_dir(),
        _ => false,
    }
}

/// `DirectoryInfo.GetFiles("*.exe", TopDirectoryOnly)`: returns full paths.
fn exe_files_in(directory: &Path) -> std::io::Result<Vec<String>> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(directory)? {
        let entry = entry?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        // GetFiles pattern "*.exe" matches 8.3 long extensions too on Windows;
        // the faithful plain-extension case covers normal installs.
        if ends_with_exe_ignore_case(&name) && !entry_is_dir(&entry) {
            out.push(entry.path().to_string_lossy().into_owned());
        }
    }
    Ok(out)
}

fn scan_directory_uncached(directory: &Path) -> std::io::Result<ScanDirectoryResult> {
    let base = full_path(&directory.to_string_lossy());
    let base_path = Path::new(&base);
    let mut results = exe_files_in(base_path)?;
    let mut bin_subdirs: Vec<String> = Vec::new();
    let mut other_subdirs: Vec<String> = Vec::new();
    let mut maybe_subdirs: Vec<String> = Vec::new();

    let entries = std::fs::read_dir(base_path)?;
    let mut dirs: Vec<(PathBuf, String)> = Vec::new();
    for entry in entries {
        let entry = entry?;
        if entry_is_dir(&entry) {
            let name = entry.file_name();
            dirs.push((entry.path(), name.to_string_lossy().into_owned()));
        }
    }

    let names = binary_directory_names();
    for (subdir, sub_name) in dirs {
        if names
            .iter()
            .any(|n| starts_with_ignore_case(&sub_name, n))
        {
            let sub_path = subdir.to_string_lossy().into_owned();
            bin_subdirs.push(sub_path.clone());
            if let Ok(files) = exe_files_in(Path::new(&sub_path)) {
                results.extend(files);
            }
        } else {
            let chars: Vec<char> = sub_name.chars().collect();
            if chars.len() == 5 && chars[2] == '-' {
                continue;
            }
            let sub_path = subdir.to_string_lossy().into_owned();
            if chars.len() > 3 {
                other_subdirs.push(sub_path);
            } else {
                maybe_subdirs.push(sub_path);
            }
        }
    }

    if results.is_empty() && bin_subdirs.is_empty() {
        other_subdirs.extend(maybe_subdirs);
    }

    results.retain(|p| {
        let name = get_file_name(p);
        !name.eq_ignore_ascii_case("7z.exe")
    });

    Ok(ScanDirectoryResult {
        executable_files: results,
        bin_subdirs,
        other_subdirs,
    })
}

/// `AppExecutablesSearcher.ScanDirectory(DirectoryInfo)`.
pub fn scan_directory(directory: &Path) -> std::io::Result<ScanDirectoryResult> {
    let key = cache_key(directory);
    if let Ok(guard) = scan_cache().lock() {
        if let Some(cached) = guard.get(&key) {
            return Ok(cached.clone());
        }
    }
    let result = scan_directory_uncached(directory)?;
    if let Ok(mut guard) = scan_cache().lock() {
        guard.insert(key, result.clone());
    }
    Ok(result)
}

/// `SortListExecutables(targets, targetString)`. Inputs are full file paths.
pub fn sort_list_executables(targets: Vec<String>, target_string: &str) -> Vec<String> {
    let report_in_name = super::util::contains_ignore_case(target_string, "report");
    let crash_in_name = super::util::contains_ignore_case(target_string, "crash");

    let penalty = |file_name: &str| -> i32 {
        if file_name.eq_ignore_ascii_case("uninstaller.exe")
            || file_name.eq_ignore_ascii_case("uninstall.exe")
            || super::util::contains_ignore_case(file_name, "unins00")
        {
            return 20;
        }
        if !report_in_name && super::util::contains_ignore_case(file_name, "report") {
            return 10;
        }
        if !crash_in_name && super::util::contains_ignore_case(file_name, "crash") {
            return 10;
        }
        if super::util::contains_ignore_case(file_name, "uninsta") {
            return 4;
        }
        if super::util::contains_ignore_case(file_name, "unins") {
            return 2;
        }
        0
    };

    let mut scored: Vec<(i32, String)> = targets
        .into_iter()
        .map(|path| {
            let start = path.rfind(['\\', '/']).map_or(0, |i| i + 1);
            let name = &path[start..];
            let p = penalty(name);
            let distance = sift4::Sift4::simplest_distance(Some(name), Some(target_string), 3);
            (distance + p, path)
        })
        .collect();
    scored.sort_by_key(|(score, _)| *score);
    scored.into_iter().map(|(_, p)| p).collect()
}
