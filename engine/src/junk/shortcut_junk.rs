//! Port of `UninstallTools/Junk/Finders/Misc/ShortcutJunk.cs`.

use std::collections::HashSet;
use std::path::Path;
use std::sync::{Arc, Mutex};

use app_model::entry::ApplicationUninstallerEntry;
use app_model::junk::confidence::{ConfidenceGenerators, ConfidenceRecords};
use app_model::junk::containers::{FileSystemJunk, FsJunkPath, IJunkResult};
use app_model::junk::IJunkCreator;
use app_model::localisation;
use app_model::uninstaller_type::UninstallerType;
use kloc_tools::extensions::string_ext::{self, Comparison};
use kloc_tools::native::csidl::Csidl;
use kloc_tools::tools::{path_tools, windows_tools};

use crate::junk::finders_base::{file_name, name_without_extension, source_of};

#[derive(Debug, Clone)]
struct Shortcut {
    link_filename: String,
    link_target: String,
}

fn collect_lnk_files(directory: Csidl, recursive: bool, out: &mut Vec<String>) {
    let root = windows_tools::get_environment_path(directory);
    let mut stack = vec![std::path::PathBuf::from(&root)];
    while let Some(dir) = stack.pop() {
        let Ok(read_dir) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut entries: Vec<_> = read_dir.filter_map(|e| e.ok()).collect();
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
            if is_dir {
                if recursive {
                    stack.push(entry.path());
                }
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if string_ext::ends_with(&name, ".lnk", Comparison::OrdinalIgnoreCase) {
                out.push(entry.path().to_string_lossy().to_string());
            }
        }
    }
}

fn get_shortcuts() -> Vec<Shortcut> {
    let syspath = windows_tools::get_environment_path(Csidl::Windows);
    let mut all_files: Vec<String> = Vec::new();
    collect_lnk_files(Csidl::Programs, true, &mut all_files);
    collect_lnk_files(Csidl::CommonPrograms, true, &mut all_files);
    collect_lnk_files(Csidl::Desktopdirectory, false, &mut all_files);
    collect_lnk_files(Csidl::CommonDesktopdirectory, false, &mut all_files);

    let mut seen: HashSet<String> = HashSet::new();
    let mut results = Vec::new();
    for link_filename in all_files {
        if !seen.insert(link_filename.clone()) {
            continue;
        }
        let Ok(target) = windows_tools::resolve_shortcut(&link_filename) else {
            continue;
        };
        if target.is_empty()
            || path_tools::sub_path_is_inside_base_path(
                Some(&syspath),
                Some(&target),
                true,
                true,
            )
            || path_tools::sub_path_is_inside_base_path(
                Some(app_model::config::UninstallToolsGlobalConfig::app_location()),
                Some(&target),
                true,
                true,
            )
        {
            continue;
        }
        results.push(Shortcut {
            link_filename,
            link_target: target,
        });
    }
    results
}

/// `ShortcutJunk`.
#[derive(Debug, Default)]
pub struct ShortcutJunk {
    all_uninstallers: Mutex<Vec<ApplicationUninstallerEntry>>,
    links: Mutex<Vec<Shortcut>>,
}

impl ShortcutJunk {
    fn create_junk_node(
        &self,
        source: &Shortcut,
        entry: &Arc<ApplicationUninstallerEntry>,
        creator: Arc<dyn IJunkCreator>,
    ) -> Arc<FileSystemJunk> {
        Arc::new(FileSystemJunk::new(
            FsJunkPath::File(source.link_filename.clone()),
            Some(entry.clone()),
            creator,
        ))
    }

    fn get_links_pointing_to_location(
        &self,
        links: &[Shortcut],
        all: &[ApplicationUninstallerEntry],
        selector: impl Fn(&ApplicationUninstallerEntry) -> String,
        entry: &Arc<ApplicationUninstallerEntry>,
        creator: &Arc<dyn IJunkCreator>,
    ) -> Vec<Arc<FileSystemJunk>> {
        let target = selector(entry);
        let target_is_safe = !all
            .iter()
            .filter(|x| x.instance_id != entry.instance_id)
            .any(|x| path_tools::paths_equal(&selector(x), &target));
        let mut out = Vec::new();
        for source in links {
            if string_ext::contains_with(
                &source.link_target,
                &target,
                Comparison::InvariantIgnoreCase,
            ) {
                let result = self.create_junk_node(source, entry, creator.clone());
                if !target_is_safe {
                    result
                        .base
                        .confidence
                        .add_record(ConfidenceRecords::DIRECTORY_STILL_USED);
                }
                out.push(result);
            }
        }
        out
    }

    fn get_links_pointing_to_steam_app(
        &self,
        links: &[Shortcut],
        target: &Arc<ApplicationUninstallerEntry>,
        creator: &Arc<dyn IJunkCreator>,
    ) -> Vec<Arc<FileSystemJunk>> {
        let raw = target
            .rating_id()
            .or_else(|| target.registry_key_name.clone())
            .unwrap_or_default();
        let app_id: String = raw.chars().filter(|c| c.is_ascii_digit()).collect();
        let mut out = Vec::new();
        if app_id.is_empty() {
            return out;
        }
        for source in links {
            if source.link_target.contains(&app_id)
                && string_ext::contains_with(
                    &source.link_target,
                    "steam",
                    Comparison::OrdinalIgnoreCase,
                )
            {
                out.push(self.create_junk_node(source, target, creator.clone()));
            }
        }
        out
    }
}

impl IJunkCreator for ShortcutJunk {
    fn setup(&self, all_uninstallers: &[ApplicationUninstallerEntry]) {
        *self.all_uninstallers.lock().unwrap() = all_uninstallers.to_vec();
        *self.links.lock().unwrap() = get_shortcuts();
    }

    fn find_junk(&self, target: &Arc<ApplicationUninstallerEntry>) -> Vec<Arc<dyn IJunkResult>> {
        let links = self.links.lock().unwrap().clone();
        let all = self.all_uninstallers.lock().unwrap().clone();
        let creator = source_of::<ShortcutJunk>();
        let mut results: Vec<Arc<FileSystemJunk>> = Vec::new();

        if let Some(loc) = target.install_location() {
            if !loc.is_empty() {
                let found = self.get_links_pointing_to_location(
                    &links,
                    &all,
                    |e| e.install_location().unwrap_or_default().to_string(),
                    target,
                    &creator,
                );
                for x in found {
                    x.base
                        .confidence
                        .add_record(ConfidenceRecords::EXPLICIT_CONNECTION);
                    results.push(x);
                }
            }
        }

        if target.uninstaller_kind == UninstallerType::Steam {
            results.extend(self.get_links_pointing_to_steam_app(&links, target, &creator));
        } else {
            if let Some(unin_full) = target.uninstaller_full_filename() {
                if !unin_full.is_empty() {
                    let found = self.get_links_pointing_to_location(
                        &links,
                        &all,
                        |e| e.uninstaller_full_filename().unwrap_or_default().to_string(),
                        target,
                        &creator,
                    );
                    for x in found {
                        x.base
                            .confidence
                            .add_record(ConfidenceRecords::EXPLICIT_CONNECTION);
                        results.push(x);
                    }
                }
            }
            if let Some(unin_loc) = target.uninstaller_location() {
                if !unin_loc.is_empty() {
                    let found = self.get_links_pointing_to_location(
                        &links,
                        &all,
                        |e| e.uninstaller_location().unwrap_or_default().to_string(),
                        target,
                        &creator,
                    );
                    for possible in found {
                        if results.iter().all(|result| {
                            !path_tools::paths_equal(
                                result.path.full_name(),
                                possible.path.full_name(),
                            )
                        }) {
                            results.push(possible);
                        }
                    }
                }
            }
        }

        let mut kept: Vec<Arc<dyn IJunkResult>> = Vec::new();
        for junk_node in results {
            let name = name_without_extension(&file_name(junk_node.path.full_name()));
            let recs = ConfidenceGenerators::generate_confidence(&name, target);
            junk_node.base.confidence.add_range(&recs);
            if !junk_node.base.confidence.is_empty() {
                kept.push(junk_node as Arc<dyn IJunkResult>);
            }
        }
        kept
    }

    fn category_name(&self) -> String {
        localisation::JUNK_SHORTCUT_GROUP_NAME.to_string()
    }
}

#[allow(dead_code)]
fn _unused_path(_: &Path) {}
