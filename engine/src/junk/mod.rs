//! Port of `UninstallTools/Junk` engine half: `JunkManager`, `StartupJunkNode`
//! and the junk creators. Confidence, containers and traits live in
//! `app-model::junk`.

pub mod drive;
pub mod finders_base;
pub mod program_files_orphans;
pub mod registry;
pub mod shortcut_junk;
pub mod startup_junk;

use std::collections::HashSet;
use std::path::Path;
use std::sync::{Arc, Mutex};

use app_model::config::UninstallToolsGlobalConfig;
use app_model::entry::ApplicationUninstallerEntry;
use app_model::junk::confidence::{ConfidenceCollection, ConfidenceRecord};
use app_model::junk::containers::{FileSystemJunk, IJunkResult, JunkResultBase};
use app_model::junk::IJunkCreator;
use app_model::localisation;
use app_model::progress::ListGenerationProgress;
use app_model::startup::{StartupEntryBase, StartupKind};
use kloc_tools::extensions::string_ext::{self, Comparison};
use kloc_tools::native::csidl::Csidl;
use kloc_tools::tools::{path_tools, windows_tools};

use crate::startup;

/// `StartupJunkNode.ConfidenceStartupIsRunOnce`.
pub const CONFIDENCE_STARTUP_IS_RUN_ONCE: ConfidenceRecord = ConfidenceRecord::with_reason(
    -5,
    localisation::CONFIDENCE_STARTUP_IS_RUN_ONCE,
);

/// `StartupJunkNode.ConfidenceStartupMatched`.
pub const CONFIDENCE_STARTUP_MATCHED: ConfidenceRecord = ConfidenceRecord::with_reason(
    6,
    localisation::CONFIDENCE_STARTUP_STARTUP_MATCHED,
);

/// `StartupJunkNode`.
pub struct StartupJunkNode {
    pub base: JunkResultBase,
    entry: Mutex<StartupEntryBase>,
}

impl std::fmt::Debug for StartupJunkNode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StartupJunkNode")
            .field("base", &self.base)
            .finish()
    }
}

impl StartupJunkNode {
    pub fn new(
        entry: StartupEntryBase,
        application: Option<Arc<ApplicationUninstallerEntry>>,
        source: Arc<dyn IJunkCreator>,
    ) -> Self {
        let node = Self {
            base: JunkResultBase::new(application, source),
            entry: Mutex::new(entry),
        };
        node.base.confidence.add_record(CONFIDENCE_STARTUP_MATCHED);
        {
            let entry = node.entry.lock().unwrap();
            if matches!(entry.kind, StartupKind::Normal) && entry.is_run_once {
                // RunOnce entries may exist only to clean up after the uninstall
                // on next boot, so keep them out of automatic removal.
                node.base.confidence.add_record(CONFIDENCE_STARTUP_IS_RUN_ONCE);
            }
        }
        node
    }

    pub fn entry(&self) -> StartupEntryBase {
        self.entry.lock().unwrap().clone()
    }
}

impl IJunkResult for StartupJunkNode {
    fn confidence(&self) -> &ConfidenceCollection {
        &self.base.confidence
    }

    fn backup(&self, backup_directory: &str) -> Result<(), String> {
        let dir = self.base.create_backup_directory(backup_directory)?;
        let p = Path::new(&dir).join("Startup");
        std::fs::create_dir_all(&p).map_err(|e| e.to_string())?;
        let p = p.to_string_lossy().to_string();
        let mut entry = self.entry.lock().unwrap();
        startup::create_backup(&mut entry, &p);
        Ok(())
    }

    fn delete(&self) -> Result<(), String> {
        let mut entry = self.entry.lock().unwrap();
        startup::delete_entry(&mut entry);
        Ok(())
    }

    fn source(&self) -> &Arc<dyn IJunkCreator> {
        &self.base.source
    }

    fn application(&self) -> Option<&Arc<ApplicationUninstallerEntry>> {
        self.base.application.as_ref()
    }

    fn get_display_name(&self) -> String {
        self.entry
            .lock()
            .unwrap()
            .to_display_string()
            .unwrap_or_default()
    }

    fn open(&self) -> Result<(), String> {
        let entry = self.entry.lock().unwrap().clone();
        startup::open_startup_entry_locations(&[entry]);
        Ok(())
    }

    fn to_long_string(&self) -> String {
        self.base.to_long_string(&self.get_display_name())
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl std::fmt::Display for StartupJunkNode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&app_model::junk::containers::junk_to_string(
            "StartupJunkNode",
            &self.get_display_name(),
        ))
    }
}

/// `Path.GetFullPath` lexical normalization (no filesystem access). Returns
/// `None` where .NET would throw (invalid path characters, empty).
fn attempt_full_path(path: &str) -> Option<String> {
    if path.is_empty() || path.contains('\0') || path.chars().any(|c| matches!(c, '<' | '>' | '|' | '"')) {
        return None;
    }
    std::path::absolute(Path::new(path))
        .ok()
        .map(|p| p.to_string_lossy().to_string())
}

/// `JunkManager.GetProhibitedLocations`.
fn get_prohibited_locations() -> HashSet<String> {
    let mut results = HashSet::new();
    let mut add_range = |paths: Vec<String>| {
        for path in paths {
            if path.trim().is_empty() {
                continue;
            }
            if let Some(full) = attempt_full_path(&path) {
                results.insert(full.to_lowercase());
            }
        }
    };

    add_range(
        Csidl::ALL
            .iter()
            .map(|c| windows_tools::get_environment_path(*c))
            .collect(),
    );
    add_range(UninstallToolsGlobalConfig::known_folder_list().to_vec());
    results
}

fn junk_does_not_point_to_directories(arg: &Arc<dyn IJunkResult>, prohibited: &HashSet<String>) -> bool {
    let Some(fs) = arg.as_any().downcast_ref::<FileSystemJunk>() else {
        return true;
    };
    !prohibited.contains(&fs.path.full_name().to_lowercase())
}

/// `JunkManager.JunkDoesNotPointToSelf`.
fn junk_does_not_point_to_self(arg: &Arc<dyn IJunkResult>) -> bool {
    let app_location = UninstallToolsGlobalConfig::app_location();
    if let Some(fs) = arg.as_any().downcast_ref::<FileSystemJunk>() {
        return !string_ext::starts_with(
            fs.path.full_name(),
            app_location,
            Comparison::OrdinalIgnoreCase,
        );
    }
    if let Some(startup_node) = arg.as_any().downcast_ref::<StartupJunkNode>() {
        let entry = startup_node.entry();
        if let Some(cmd_path) = &entry.command_file_path {
            return !string_ext::starts_with(
                cmd_path,
                app_location,
                Comparison::OrdinalIgnoreCase,
            );
        }
        return true;
    }
    true
}

/// `JunkManager.RemoveDuplicates`. Group by application reference, then by
/// normalized display name lowered invariant; merge confidence parts into the
/// first result of each group.
fn remove_duplicates(input: Vec<Arc<dyn IJunkResult>>) -> Vec<Arc<dyn IJunkResult>> {
    struct InnerGroup {
        name_key: String,
        first: Arc<dyn IJunkResult>,
    }
    struct OuterGroup {
        app_key: Option<usize>,
        groups: Vec<InnerGroup>,
    }

    let mut outer: Vec<OuterGroup> = Vec::new();
    for junk in input {
        let app_key = junk
            .application()
            .map(|a| Arc::as_ptr(a) as usize);
        let display_name = junk.get_display_name();
        let name_key = path_tools::normalize_path(Some(&display_name))
            .unwrap_or(display_name)
            .to_lowercase();

        let outer_idx = match outer.iter().position(|g| g.app_key == app_key) {
            Some(i) => i,
            None => {
                outer.push(OuterGroup {
                    app_key,
                    groups: Vec::new(),
                });
                outer.len() - 1
            }
        };
        let groups = &mut outer[outer_idx].groups;
        match groups.iter().position(|g| g.name_key == name_key) {
            Some(i) => {
                let parts = junk.confidence().confidence_parts();
                groups[i].first.confidence().add_range(&parts);
            }
            None => groups.push(InnerGroup {
                name_key,
                first: junk,
            }),
        }
    }

    let mut out = Vec::new();
    for g in outer {
        for inner in g.groups {
            out.push(inner.first);
        }
    }
    out
}

/// `JunkManager.CleanUpResults`.
fn clean_up_results(input: Vec<Arc<dyn IJunkResult>>) -> Vec<Arc<dyn IJunkResult>> {
    let prohibited = get_prohibited_locations();
    remove_duplicates(input)
        .into_iter()
        .filter(|x| junk_does_not_point_to_directories(x, &prohibited))
        .filter(|x| junk_does_not_point_to_self(x))
        .collect()
}

/// Creators in the same order as the C# `ReflectionTools` scan. Reflection
/// returns types in assembly metadata order, which for this project follows
/// the source path order below.
fn create_scanners() -> Vec<Arc<dyn IJunkCreator>> {
    use crate::factory::steam_factory::{SteamFactory, SteamFactoryHandle};
    use crate::junk::drive::{
        CommonDriveJunkScanner, InstallLocationScanner, PrefetchScanner,
        SpecificUninstallerKindScanner, UninstallerLocationScanner, WerScanner,
    };
    use crate::junk::registry::{
        AppCompatFlagScanner, AudioPolicyConfigScanner, ComScanner, DebugTracingScanner,
        EventLogScanner, FirewallRuleScanner, HeapLeakDetectionScanner,
        InstallerFoldersScanner, RegisteredApplicationsFinder, SoftwareRegKeyScanner,
        TracingScanner, UninstallerKeySearcher, UserAssistScanner,
    };
    use crate::junk::shortcut_junk::ShortcutJunk;

    vec![
        Arc::new(SteamFactoryHandle(Arc::new(SteamFactory))),
        Arc::new(CommonDriveJunkScanner::default()),
        Arc::new(InstallLocationScanner::default()),
        Arc::new(PrefetchScanner::default()),
        Arc::new(SpecificUninstallerKindScanner),
        Arc::new(UninstallerLocationScanner::default()),
        Arc::new(WerScanner::default()),
        Arc::new(ShortcutJunk::default()),
        Arc::new(startup_junk::StartupJunk),
        Arc::new(AppCompatFlagScanner),
        Arc::new(AudioPolicyConfigScanner),
        Arc::new(ComScanner::default()),
        Arc::new(DebugTracingScanner),
        Arc::new(EventLogScanner::default()),
        Arc::new(FirewallRuleScanner::default()),
        Arc::new(HeapLeakDetectionScanner::default()),
        Arc::new(InstallerFoldersScanner::default()),
        Arc::new(RegisteredApplicationsFinder::default()),
        Arc::new(SoftwareRegKeyScanner::default()),
        Arc::new(TracingScanner::default()),
        Arc::new(UninstallerKeySearcher::default()),
        Arc::new(UserAssistScanner),
        Arc::new(program_files_orphans::ProgramFilesOrphans::new()),
    ]
}

/// `JunkManager.FindJunk`.
pub fn find_junk(
    targets: &[Arc<ApplicationUninstallerEntry>],
    all_uninstallers: &[ApplicationUninstallerEntry],
    progress_callback: &app_model::progress::ListGenerationCallback,
) -> Vec<Arc<dyn IJunkResult>> {
    let _ = progress_callback(&ListGenerationProgress::new(
        -1,
        0,
        localisation::JUNK_PROGRESS_STARTUP,
    ));

    let scanners = create_scanners();
    for creator in &scanners {
        creator.setup(all_uninstallers);
    }

    let mut results: Vec<Arc<dyn IJunkResult>> = Vec::new();
    let mut progress = 0i32;
    for creator in &scanners {
        let scanner_index = progress;
        progress += 1;
        let mut entry_progress = 0i32;
        for target in targets {
            let mut scanner_progress = ListGenerationProgress::new(
                scanner_index,
                scanners.len() as i32,
                creator.category_name(),
            );
            scanner_progress.inner = Some(Box::new(ListGenerationProgress::new(
                entry_progress,
                targets.len() as i32,
                target.display_name(),
            )));
            entry_progress += 1;
            let _ = progress_callback(&scanner_progress);

            // C# catches SystemException and reports it; in Rust the creators
            // are fallible by value and per-item I/O errors are already traced
            // inside the creators.
            results.extend(creator.find_junk(target));
        }
    }

    let _ = progress_callback(&ListGenerationProgress::new(
        -1,
        0,
        localisation::JUNK_PROGRESS_FINISHING,
    ));

    for target in targets {
        results.extend(target.additional_junk.iter().cloned());
    }

    clean_up_results(results)
}

/// `JunkManager.FindProgramFilesJunk`.
pub fn find_program_files_junk(
    all_uninstallers: &[ApplicationUninstallerEntry],
) -> Vec<Arc<dyn IJunkResult>> {
    let scanner = Arc::new(program_files_orphans::ProgramFilesOrphans::new());
    scanner.setup(all_uninstallers);
    let found: Vec<Arc<dyn IJunkResult>> = scanner
        .find_all_junk()
        .into_iter()
        .map(|x| x as Arc<dyn IJunkResult>)
        .collect();
    clean_up_results(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::junk::program_files_orphans::ProgramFilesOrphans;

    fn dummy_creator() -> Arc<dyn IJunkCreator> {
        Arc::new(ProgramFilesOrphans::new())
    }

    #[test]
    fn startup_node_confidence_matches_csharp() {
        let mut entry = StartupEntryBase::default();
        entry.command = Some("C:\\app.exe".into());
        let node = StartupJunkNode::new(entry.clone(), None, dummy_creator());
        assert_eq!(node.confidence().get_raw_confidence(), 6);
        assert_eq!(node.get_display_name(), "C:\\app.exe");

        entry.is_run_once = true;
        let node = StartupJunkNode::new(entry.clone(), None, dummy_creator());
        assert_eq!(node.confidence().get_raw_confidence(), 1);
        assert!(node
            .confidence()
            .confidence_parts()
            .contains(&CONFIDENCE_STARTUP_IS_RUN_ONCE));

        entry.kind = StartupKind::Service;
        let node = StartupJunkNode::new(entry, None, dummy_creator());
        assert_eq!(node.confidence().get_raw_confidence(), 6);
    }

    #[test]
    fn remove_duplicates_merges_in_encounter_order() {
        let source = dummy_creator();
        let fs1 = Arc::new(FileSystemJunk::new(
            app_model::junk::containers::FsJunkPath::Directory("C:\\Foo".into()),
            None,
            source.clone(),
        ));
        fs1.confidence().add(2);
        let fs2 = Arc::new(FileSystemJunk::new(
            app_model::junk::containers::FsJunkPath::Directory("C:\\Foo\\".into()),
            None,
            source.clone(),
        ));
        fs2.confidence().add(4);
        let fs3 = Arc::new(FileSystemJunk::new(
            app_model::junk::containers::FsJunkPath::Directory("C:\\Bar".into()),
            None,
            source,
        ));
        fs3.confidence().add(1);

        let out = remove_duplicates(vec![
            fs1.clone() as Arc<dyn IJunkResult>,
            fs2 as Arc<dyn IJunkResult>,
            fs3 as Arc<dyn IJunkResult>,
        ]);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].get_display_name(), "C:\\Foo");
        assert_eq!(out[0].confidence().get_raw_confidence(), 6);
        assert_eq!(out[1].get_display_name(), "C:\\Bar");
    }
}
