//! Port of `UninstallTools/Junk/Finders/Drive/*`.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use app_model::config::UninstallToolsGlobalConfig;
use app_model::entry::ApplicationUninstallerEntry;
use app_model::junk::confidence::{
    ConfidenceGenerators, ConfidenceRecord, ConfidenceRecords,
};
use app_model::junk::containers::{
    FileSystemJunk, FsJunkPath, IJunkResult, RegistryKeyJunk,
};
use app_model::junk::IJunkCreator;
use app_model::localisation;
use app_model::uninstaller_type::UninstallerType;
use kloc_tools::extensions::string_ext::{self, Comparison};
use kloc_tools::native::csidl::Csidl;
use kloc_tools::tools::{guid_tools, path_tools, windows_tools};

use crate::junk::finders_base::*;

// ---------------------------------------------------------------------------
// CommonDriveJunkScanner
// ---------------------------------------------------------------------------

/// `CommonDriveJunkScanner`.
#[derive(Debug, Default)]
pub struct CommonDriveJunkScanner {
    folders_to_check: Mutex<Vec<String>>,
    all_uninstallers: Mutex<Vec<ApplicationUninstallerEntry>>,
}

impl CommonDriveJunkScanner {
    fn find_junk_recursively(
        &self,
        directory: &Path,
        directory_full: &str,
        uninstaller: &Arc<ApplicationUninstallerEntry>,
        level: i32,
        other_locations: &[String],
        all_arcs: &[Arc<ApplicationUninstallerEntry>],
    ) -> Vec<Arc<FileSystemJunk>> {
        let mut added: Vec<Arc<FileSystemJunk>> = Vec::new();
        let mut children: Vec<Arc<FileSystemJunk>> = Vec::new();
        let source = source_of::<CommonDriveJunkScanner>();

        let mut run = || -> std::io::Result<()> {
            let read_dir = std::fs::read_dir(directory)?;
            let mut dirs: Vec<PathBuf> = Vec::new();
            for entry in read_dir {
                let entry = entry?;
                if entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                    dirs.push(entry.path());
                }
            }

            for dir in dirs {
                let dir_full = dir.to_string_lossy().to_string();
                if UninstallToolsGlobalConfig::is_system_directory(&dir_full) {
                    continue;
                }

                let mut new_node: Option<Arc<FileSystemJunk>> = None;
                if !UninstallToolsGlobalConfig::is_known_folder(&dir_full) {
                    let name = file_name(&dir_full);
                    let item_name = name_without_extension(&name);
                    let generated = generate_drive_confidence(
                        &item_name,
                        directory_full,
                        uninstaller,
                        level,
                    );
                    if !generated.is_empty() {
                        let node = Arc::new(FileSystemJunk::new(
                            FsJunkPath::Directory(dir_full.clone()),
                            Some(uninstaller.clone()),
                            source.clone(),
                        ));
                        node.base.confidence.add_range(&generated);
                        if check_if_dir_is_still_used(&dir_full, other_locations) {
                            node.base
                                .confidence
                                .add_record(ConfidenceRecords::DIRECTORY_STILL_USED);
                        }
                        added.push(node.clone());
                        new_node = Some(node);
                    }
                }

                if level > 1 {
                    continue;
                }

                let junk_nodes = self.find_junk_recursively(
                    &dir,
                    &dir_full,
                    uninstaller,
                    level + 1,
                    other_locations,
                    all_arcs,
                );
                children.extend(junk_nodes.iter().cloned());

                if let Some(node) = new_node {
                    // Directory will have nothing left after junk removal?
                    if !has_files(&dir)? {
                        let sub_dirs = sub_dirs_of(&dir)?;
                        if sub_dirs.is_empty()
                            || sub_dirs.iter().all(|d| {
                                let d_full = d.to_string_lossy().to_string();
                                junk_nodes.iter().any(|y| {
                                    path_tools::paths_equal(
                                        &d_full,
                                        y.path.full_name(),
                                    )
                                })
                            })
                        {
                            node.base
                                .confidence
                                .add_record(ConfidenceRecords::ALL_SUBDIRS_MATCHED);
                        }
                    }
                }
            }

            let keyed: Vec<(Arc<dyn IJunkResult>, String)> = added
                .iter()
                .map(|x| {
                    let fname = file_name(x.path.full_name());
                    let key = name_without_extension(&fname);
                    (x.clone() as Arc<dyn IJunkResult>, key)
                })
                .collect();
            ConfidenceGenerators::test_for_similar_names(uninstaller, all_arcs, &keyed);
            Ok(())
        };
        // C# catches any exception per directory and keeps what was collected.
        let _ = run();

        let mut results = added;
        results.extend(children);
        results
    }
}

fn has_files(dir: &Path) -> std::io::Result<bool> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        if !entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            return Ok(true);
        }
    }
    Ok(false)
}

fn sub_dirs_of(dir: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        if entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            out.push(entry.path());
        }
    }
    Ok(out)
}

fn generate_drive_confidence(
    item_name: &str,
    item_parent_path: &str,
    uninstaller: &ApplicationUninstallerEntry,
    level: i32,
) -> Vec<ConfidenceRecord> {
    let mut base_output = ConfidenceGenerators::generate_confidence_level(
        item_name,
        item_parent_path,
        level,
        uninstaller,
    );
    if !base_output.iter().any(|x| x.change > 0) {
        return Vec::new();
    }
    if UninstallToolsGlobalConfig::questionable_directory_names()
        .iter()
        .any(|x| x.eq_ignore_ascii_case(item_name))
    {
        base_output.push(ConfidenceRecords::QUESTIONABLE_DIRECTORY_NAME);
    }
    base_output
}

impl IJunkCreator for CommonDriveJunkScanner {
    fn setup(&self, all_uninstallers: &[ApplicationUninstallerEntry]) {
        *self.all_uninstallers.lock().unwrap() = all_uninstallers.to_vec();
        let mut all_dirs: Vec<String> = UninstallToolsGlobalConfig::junk_search_dirs().to_vec();
        all_dirs.extend(UninstallToolsGlobalConfig::get_all_program_files());

        let mut seen: HashSet<String> = HashSet::new();
        let mut folders = Vec::new();
        for dir in all_dirs {
            if dir.is_empty() {
                continue;
            }
            let Ok(full) = std::path::absolute(Path::new(&dir)) else {
                continue;
            };
            let full = full.to_string_lossy().to_string();
            let Ok(meta) = std::fs::metadata(&full) else {
                continue;
            };
            if !meta.is_dir() {
                continue;
            }
            if seen.insert(full.to_lowercase()) {
                folders.push(full);
            }
        }
        *self.folders_to_check.lock().unwrap() = folders;
    }

    fn find_junk(&self, target: &Arc<ApplicationUninstallerEntry>) -> Vec<Arc<dyn IJunkResult>> {
        let folders = self.folders_to_check.lock().unwrap().clone();
        let all = self.all_uninstallers.lock().unwrap().clone();
        let all_arcs: Vec<Arc<ApplicationUninstallerEntry>> =
            all.into_iter().map(Arc::new).collect();
        let other_locations = get_other_install_locations(&all_arcs_entries(&all_arcs), target);

        let mut out: Vec<Arc<dyn IJunkResult>> = Vec::new();
        for folder in folders {
            let found = self.find_junk_recursively(
                Path::new(&folder),
                &folder,
                target,
                0,
                &other_locations,
                &all_arcs,
            );
            out.extend(found.into_iter().map(|x| x as Arc<dyn IJunkResult>));
        }
        out
    }

    fn category_name(&self) -> String {
        localisation::JUNK_DRIVE_GROUP_NAME.to_string()
    }
}

/// Helper to reuse the cloned entries for `get_other_install_locations`; the
/// `Arc` slice carries the same data.
fn all_arcs_entries(arcs: &[Arc<ApplicationUninstallerEntry>]) -> Vec<ApplicationUninstallerEntry> {
    arcs.iter().map(|x| (**x).clone()).collect()
}

// ---------------------------------------------------------------------------
// InstallLocationScanner
// ---------------------------------------------------------------------------

/// `InstallLocationScanner`.
#[derive(Debug, Default)]
pub struct InstallLocationScanner {
    all_uninstallers: Mutex<Vec<ApplicationUninstallerEntry>>,
}

impl IJunkCreator for InstallLocationScanner {
    fn setup(&self, all_uninstallers: &[ApplicationUninstallerEntry]) {
        *self.all_uninstallers.lock().unwrap() = all_uninstallers.to_vec();
    }

    fn find_junk(&self, target: &Arc<ApplicationUninstallerEntry>) -> Vec<Arc<dyn IJunkResult>> {
        if !target.is_install_location_valid() {
            return Vec::new();
        }
        let all = self.all_uninstallers.lock().unwrap().clone();
        let other = get_other_install_locations(&all, target);
        let Some(loc) = target.install_location() else {
            return Vec::new();
        };
        let source = source_of::<InstallLocationScanner>();
        let Some(node) = get_junk_node_from_location(&other, loc, target, source) else {
            return Vec::new();
        };
        if target.uninstaller_kind == UninstallerType::StoreApp {
            node.base.confidence.add_record(ConfidenceRecords::IS_STORE_APP);
        }
        vec![node as Arc<dyn IJunkResult>]
    }

    fn category_name(&self) -> String {
        localisation::JUNK_DRIVE_GROUP_NAME.to_string()
    }
}

// ---------------------------------------------------------------------------
// PrefetchScanner
// ---------------------------------------------------------------------------

/// `PrefetchScanner`.
#[derive(Debug, Default)]
pub struct PrefetchScanner {
    pf_files: Mutex<Option<HashMap<String, Vec<String>>>>,
    all_uninstallers: Mutex<Vec<ApplicationUninstallerEntry>>,
}

impl IJunkCreator for PrefetchScanner {
    fn setup(&self, all_uninstallers: &[ApplicationUninstallerEntry]) {
        *self.all_uninstallers.lock().unwrap() = all_uninstallers.to_vec();
        *self.pf_files.lock().unwrap() = None;

        let prefetch_dir = combine(&windows_tools::get_environment_path(Csidl::Windows), "Prefetch");
        if !Path::new(&prefetch_dir).is_dir() {
            return;
        }
        let Ok(read_dir) = std::fs::read_dir(&prefetch_dir) else {
            return;
        };
        let mut map: HashMap<String, Vec<String>> = HashMap::new();
        for entry in read_dir {
            let Ok(entry) = entry else { continue };
            if entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                continue;
            }
            let full_path = entry.path().to_string_lossy().to_string();
            if !string_ext::ends_with(&full_path, ".pf", Comparison::OrdinalIgnoreCase) {
                continue;
            }
            let fname = file_name(&full_path);
            let Some(i) = fname.rfind('-') else { continue };
            let app_filename = &fname[..i];
            if !string_ext::ends_with(app_filename, ".exe", Comparison::OrdinalIgnoreCase) {
                continue;
            }
            map.entry(app_filename.to_lowercase())
                .or_default()
                .push(full_path);
        }
        *self.pf_files.lock().unwrap() = Some(map);
    }

    fn find_junk(&self, target: &Arc<ApplicationUninstallerEntry>) -> Vec<Arc<dyn IJunkResult>> {
        let pf_guard = self.pf_files.lock().unwrap();
        let Some(pf_files) = pf_guard.as_ref() else {
            return Vec::new();
        };
        if target.sorted_executables.as_ref().map(|v| v.is_empty()).unwrap_or(true) {
            return Vec::new();
        }

        let exes = target.get_sorted_executables();
        let target_exe_names: Vec<String> = exes
            .iter()
            .map(|x| file_name(x))
            .filter(|x| !x.is_empty())
            .map(|x| x.to_lowercase())
            .collect();

        let mut pf_file_hits: Vec<(String, String)> = Vec::new();
        for file_name in &target_exe_names {
            if let Some(hits) = pf_files.get(file_name) {
                for full_path in hits {
                    pf_file_hits.push((file_name.clone(), full_path.clone()));
                }
            }
        }

        let all = self.all_uninstallers.lock().unwrap().clone();
        let mut used_by_others: HashSet<String> = HashSet::new();
        for x in &all {
            if x.instance_id == target.instance_id {
                continue;
            }
            let Some(list) = &x.sorted_executables else { continue };
            for exe in list {
                let fname = file_name(exe);
                if !fname.is_empty() {
                    used_by_others.insert(fname.to_lowercase());
                }
            }
        }

        let source = source_of::<PrefetchScanner>();
        let mut results: Vec<Arc<dyn IJunkResult>> = Vec::new();
        for (file_name, full_path) in pf_file_hits {
            let node = Arc::new(FileSystemJunk::new(
                FsJunkPath::File(full_path),
                Some(target.clone()),
                source.clone(),
            ));
            node.base.confidence.add_record(ConfidenceRecords::EXPLICIT_CONNECTION);
            if used_by_others.contains(&file_name) {
                node.base
                    .confidence
                    .add_record(ConfidenceRecords::USED_BY_SIMILAR_NAMED_APP);
            }
            results.push(node as Arc<dyn IJunkResult>);
        }
        results
    }

    fn category_name(&self) -> String {
        "Prefetch".to_string()
    }
}

// ---------------------------------------------------------------------------
// SpecificUninstallerKindScanner
// ---------------------------------------------------------------------------

/// `SpecificUninstallerKindScanner`.
#[derive(Debug, Default)]
pub struct SpecificUninstallerKindScanner;

impl IJunkCreator for SpecificUninstallerKindScanner {
    fn setup(&self, _all_uninstallers: &[ApplicationUninstallerEntry]) {}

    fn find_junk(&self, target: &Arc<ApplicationUninstallerEntry>) -> Vec<Arc<dyn IJunkResult>> {
        let Some(uninstaller) = target.uninstaller_full_filename() else {
            return Vec::new();
        };
        if uninstaller.is_empty() || !Path::new(uninstaller).is_file() {
            return Vec::new();
        }
        let source = source_of::<SpecificUninstallerKindScanner>();
        let path = match target.uninstaller_kind {
            UninstallerType::InstallShield => {
                let Some(dir_path) = directory_name(uninstaller) else {
                    return Vec::new();
                };
                if dir_path.is_empty() {
                    return Vec::new();
                }
                FsJunkPath::Directory(dir_path)
            }
            UninstallerType::InnoSetup | UninstallerType::Nsis => {
                FsJunkPath::File(uninstaller.to_string())
            }
            UninstallerType::Msiexec => {
                if string_ext::ends_with(uninstaller, "msiexec.exe", Comparison::OrdinalIgnoreCase)
                {
                    return Vec::new();
                }
                #[cfg(windows)]
                {
                    use std::os::windows::fs::MetadataExt;
                    if let Ok(meta) = std::fs::metadata(uninstaller) {
                        if (meta.file_attributes() & 0x4) != 0 {
                            return Vec::new();
                        }
                    }
                }
                FsJunkPath::File(uninstaller.to_string())
            }
            _ => return Vec::new(),
        };

        let node = Arc::new(FileSystemJunk::new(path, Some(target.clone()), source));
        node.base.confidence.add_record(ConfidenceRecords::EXPLICIT_CONNECTION);
        vec![node as Arc<dyn IJunkResult>]
    }

    fn category_name(&self) -> String {
        localisation::JUNK_DRIVE_GROUP_NAME.to_string()
    }
}

// ---------------------------------------------------------------------------
// UninstallerLocationScanner
// ---------------------------------------------------------------------------

/// `UninstallerLocationScanner`.
#[derive(Debug, Default)]
pub struct UninstallerLocationScanner {
    all_program_files: Mutex<Vec<String>>,
    all_uninstallers: Mutex<Vec<ApplicationUninstallerEntry>>,
}

impl IJunkCreator for UninstallerLocationScanner {
    fn setup(&self, all_uninstallers: &[ApplicationUninstallerEntry]) {
        *self.all_program_files.lock().unwrap() =
            UninstallToolsGlobalConfig::get_all_program_files();
        *self.all_uninstallers.lock().unwrap() = all_uninstallers.to_vec();
    }

    fn find_junk(&self, target: &Arc<ApplicationUninstallerEntry>) -> Vec<Arc<dyn IJunkResult>> {
        let Some(unin_loc) = target.uninstaller_location() else {
            return Vec::new();
        };
        if unin_loc.is_empty() {
            return Vec::new();
        }
        let all = self.all_uninstallers.lock().unwrap().clone();
        let mut out: Vec<Arc<dyn IJunkResult>> = Vec::new();

        let in_program_files = self
            .all_program_files
            .lock()
            .unwrap()
            .iter()
            .any(|x| string_ext::starts_with(unin_loc, x, Comparison::InvariantIgnoreCase));

        if in_program_files
            && !check_if_dir_is_still_used(unin_loc, &get_other_install_locations(&all, target))
        {
            let source = source_of::<UninstallerLocationScanner>();
            if let Some(node) = get_junk_node_from_location(&[], unin_loc, target, source) {
                out.push(node as Arc<dyn IJunkResult>);
            }
        } else if target.uninstaller_kind == UninstallerType::Msiexec
            && target.bundle_provider_key != guid_tools::EMPTY
        {
            let Ok(read_dir) = std::fs::read_dir(unin_loc) else {
                return out;
            };
            let pattern = format!("{{{}}}", guid_tools::format_guid(&target.bundle_provider_key));
            let source = source_of::<UninstallerLocationScanner>();
            for entry in read_dir {
                let Ok(entry) = entry else { continue };
                let fname = entry.file_name().to_string_lossy().to_string();
                if !string_ext::contains_with(&fname, &pattern, Comparison::OrdinalIgnoreCase) {
                    continue;
                }
                let full = entry.path().to_string_lossy().to_string();
                let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
                let fs_path = if is_dir {
                    FsJunkPath::Directory(full)
                } else {
                    FsJunkPath::File(full)
                };
                let junk = Arc::new(FileSystemJunk::new(fs_path, Some(target.clone()), source.clone()));
                junk.base.confidence.add_record(ConfidenceRecords::EXPLICIT_CONNECTION);
                out.push(junk as Arc<dyn IJunkResult>);
            }
        }
        out
    }

    fn category_name(&self) -> String {
        localisation::JUNK_UNINSTALLER_LOCATION_GROUP_NAME.to_string()
    }
}

// ---------------------------------------------------------------------------
// WerScanner
// ---------------------------------------------------------------------------

/// `WerScanner`.
#[derive(Debug, Default)]
pub struct WerScanner {
    wer_report_paths: Mutex<Vec<String>>,
}

fn rfind_ignore_case(haystack: &str, needle: &str) -> Option<usize> {
    if needle.is_empty() || needle.len() > haystack.len() {
        return None;
    }
    let h = haystack.as_bytes();
    let n = needle.as_bytes();
    let mut i = h.len() - n.len() + 1;
    while i > 0 {
        i -= 1;
        if h[i..i + n.len()].eq_ignore_ascii_case(n) {
            return Some(i);
        }
    }
    None
}

impl IJunkCreator for WerScanner {
    fn setup(&self, _all_uninstallers: &[ApplicationUninstallerEntry]) {
        let archives: Vec<String> = [
            windows_tools::get_environment_path(Csidl::CommonAppdata),
            windows_tools::get_environment_path(Csidl::LocalAppdata),
        ]
        .into_iter()
        .flat_map(|x| {
            [
                combine(&x, r"Microsoft\Windows\WER\ReportArchive"),
                combine(&x, r"Microsoft\Windows\WER\ReportQueue"),
            ]
        })
        .filter(|x| Path::new(x).is_dir())
        .collect();

        let mut paths: Vec<String> = Vec::new();
        for archive in archives {
            if let Ok(read_dir) = std::fs::read_dir(&archive) {
                for entry in read_dir {
                    let Ok(entry) = entry else { continue };
                    if entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                        paths.push(entry.path().to_string_lossy().to_string());
                    }
                }
            }
        }
        *self.wer_report_paths.lock().unwrap() = paths;
    }

    fn find_junk(&self, target: &Arc<ApplicationUninstallerEntry>) -> Vec<Arc<dyn IJunkResult>> {
        if target.sorted_executables.as_ref().map(|v| v.is_empty()).unwrap_or(true) {
            return Vec::new();
        }
        const CRASH_LABEL: &str = "AppCrash_";
        let exes = target.get_sorted_executables();
        let app_executables: Vec<String> = exes.iter().map(|x| file_name(x)).collect();
        let report_paths = self.wer_report_paths.lock().unwrap().clone();
        let source = source_of::<WerScanner>();
        let mut out: Vec<Arc<dyn IJunkResult>> = Vec::new();

        for report_path in report_paths {
            let Some(idx) = rfind_ignore_case(&report_path, CRASH_LABEL) else {
                continue;
            };
            if idx == 0 {
                continue;
            }
            let start = idx + CRASH_LABEL.len();
            let Some(rel_end) = report_path[start..].find('_') else {
                continue;
            };
            let count = rel_end;
            if count <= 1 {
                continue;
            }
            let filename = &report_path[start..start + count];
            if app_executables
                .iter()
                .any(|x| string_ext::starts_with(x, filename, Comparison::InvariantIgnoreCase))
            {
                let node = Arc::new(FileSystemJunk::new(
                    FsJunkPath::Directory(report_path.clone()),
                    Some(target.clone()),
                    source.clone(),
                ));
                node.base.confidence.add_record(ConfidenceRecords::EXPLICIT_CONNECTION);
                out.push(node as Arc<dyn IJunkResult>);
            }
        }
        out
    }

    fn category_name(&self) -> String {
        localisation::JUNK_WER_REPORTS_GROUP_NAME.to_string()
    }
}

// Silence unused import warnings for helpers reserved by sibling registry
// scanners.
#[allow(dead_code)]
fn _unused(_: Option<RegistryKeyJunk>) {}
