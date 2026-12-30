//! Port of `UninstallTools/Junk/ProgramFilesOrphans.cs`.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use app_model::config::UninstallToolsGlobalConfig;
use app_model::entry::ApplicationUninstallerEntry;
use app_model::junk::confidence::{ConfidenceRecord, ConfidenceRecords};
use app_model::junk::containers::{FileSystemJunk, FsJunkPath, IJunkResult};
use app_model::junk::IJunkCreator;
use app_model::localisation;
use kloc_tools::extensions::string_ext::{self, Comparison};
use kloc_tools::tools::{path_tools, windows_tools};

/// `ProgramFilesOrphans`.
#[derive(Debug)]
pub struct ProgramFilesOrphans {
    program_files_directories: Mutex<Vec<PathBuf>>,
    other_install_locations: Mutex<Vec<String>>,
    other_names: Mutex<Vec<String>>,
    other_publishers: Mutex<Vec<String>>,
}

impl Default for ProgramFilesOrphans {
    fn default() -> Self {
        Self::new()
    }
}

impl ProgramFilesOrphans {
    pub fn new() -> Self {
        Self {
            program_files_directories: Mutex::new(Vec::new()),
            other_install_locations: Mutex::new(Vec::new()),
            other_names: Mutex::new(Vec::new()),
            other_publishers: Mutex::new(Vec::new()),
        }
    }

    /// `FindAllJunk`. Returns concrete results; `JunkManager` cleans them up.
    pub fn find_all_junk(self: &Arc<Self>) -> Vec<Arc<FileSystemJunk>> {
        let mut output: Vec<Arc<FileSystemJunk>> = Vec::new();
        let dirs = self.program_files_directories.lock().unwrap().clone();
        for dir in &dirs {
            self.find_junk_recursively(&mut output, dir, 0);
        }
        output
    }

    fn contains_any_ci(haystack: &str, needles: &[String]) -> bool {
        let refs: Vec<&str> = needles.iter().map(String::as_str).collect();
        string_ext::contains_any(haystack, &refs, Comparison::CurrentCultureIgnoreCase)
    }

    /// `FindJunkRecursively`. Mirrors the C# try/catch around the whole loop:
    /// an I/O error aborts the scan of this directory only, tracing and
    /// returning to the caller. Also returns the list so callers can rely on
    /// the recursive step matching C#.
    fn find_junk_recursively(
        self: &Arc<Self>,
        return_list: &mut Vec<Arc<FileSystemJunk>>,
        parent_directory: &Path,
        level: i32,
    ) {
        if let Err(err) = self.scan_directory(return_list, parent_directory, level) {
            let _ = err;
        }
    }

    fn scan_directory(
        self: &Arc<Self>,
        return_list: &mut Vec<Arc<FileSystemJunk>>,
        parent_directory: &Path,
        level: i32,
    ) -> std::io::Result<()> {
        let meta = std::fs::metadata(parent_directory)?;
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if (meta.file_attributes() & 0x4) != 0 {
                return Ok(());
            }
        }
        #[cfg(not(windows))]
        let _ = meta;

        let other_install_locations = self.other_install_locations.lock().unwrap().clone();
        let other_names = self.other_names.lock().unwrap().clone();
        let other_publishers = self.other_publishers.lock().unwrap().clone();
        let questionable_names: Vec<String> = UninstallToolsGlobalConfig::questionable_directory_names()
            .iter()
            .map(|s| s.to_string())
            .collect();

        let read_dir = std::fs::read_dir(parent_directory)?;
        let mut sub_directories: Vec<PathBuf> = Vec::new();
        for entry in read_dir {
            let entry = entry?;
            let path = entry.path();
            if entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                sub_directories.push(path);
            }
        }

        for sub_directory in sub_directories {
            let full_name = sub_directory.to_string_lossy().to_string();
            let dir_name = path_tools::get_name(&full_name);

            if UninstallToolsGlobalConfig::is_system_directory(&full_name)
                || UninstallToolsGlobalConfig::is_known_folder(&full_name)
            {
                continue;
            }

            if Self::contains_any_ci(&full_name, &other_install_locations) {
                continue;
            }

            let questionable_dir_name = Self::contains_any_ci(&dir_name, &questionable_names);
            let name_is_used = Self::contains_any_ci(&dir_name, &other_names);

            let all_files = collect_files(&sub_directory, true)?;
            let all_files_contain_exe = all_files.iter().any(|f| {
                windows_tools::is_executable(&extension_of(f), false, true)
            });
            let immediate_files = collect_files(&sub_directory, false)?;

            let result_record: Option<ConfidenceRecord> = if !immediate_files.is_empty() {
                Some(if all_files_contain_exe {
                    ConfidenceRecords::EXECUTABLES_ARE_PRESENT
                } else {
                    ConfidenceRecords::FILES_ARE_PRESENT
                })
            } else if all_files.is_empty() {
                Some(ConfidenceRecords::IS_EMPTY_FOLDER)
            } else {
                let record = if all_files_contain_exe {
                    ConfidenceRecords::EXECUTABLES_ARE_PRESENT
                } else {
                    ConfidenceRecords::FILES_ARE_PRESENT
                };
                if level < 1 && !questionable_dir_name && !name_is_used {
                    self.find_junk_recursively(return_list, &sub_directory, level + 1);
                }
                Some(record)
            };

            let Some(result_record) = result_record else {
                continue;
            };

            let source: Arc<dyn IJunkCreator> = self.clone();
            let node = Arc::new(FileSystemJunk::new(
                FsJunkPath::Directory(full_name.clone()),
                None,
                source,
            ));
            node.confidence().add_record(result_record);

            if Self::contains_any_ci(&dir_name, &other_publishers) {
                node.confidence()
                    .add_record(ConfidenceRecords::PUBLISHER_IS_STILL_USED);
            }
            if name_is_used {
                node.confidence()
                    .add_record(ConfidenceRecords::PROGRAM_NAME_IS_STILL_USED);
            }
            if questionable_dir_name {
                node.confidence()
                    .add_record(ConfidenceRecords::QUESTIONABLE_DIRECTORY_NAME);
            }
            if all_files.len() > 100 {
                node.confidence()
                    .add_record(ConfidenceRecords::MANY_FILES_ARE_PRESENT);
            }
            // Remove 2 points for every sublevel.
            node.confidence().add(level * -2);
            let has_sub_dirs = std::fs::read_dir(&sub_directory)
                .map(|mut it| {
                    it.any(|e| {
                        e.ok()
                            .and_then(|e| e.file_type().ok())
                            .map(|t| t.is_dir())
                            .unwrap_or(false)
                    })
                })
                .unwrap_or(false);
            if !has_sub_dirs {
                node.confidence()
                    .add_record(ConfidenceRecords::FOLDER_HAS_NO_SUBDIRECTORIES);
            }

            return_list.push(node);
        }

        Ok(())
    }
}

impl IJunkCreator for ProgramFilesOrphans {
    fn setup(&self, all_uninstallers: &[ApplicationUninstallerEntry]) {
        let dirs: Vec<PathBuf> = UninstallToolsGlobalConfig::get_program_files_directories(true)
            .into_iter()
            .map(PathBuf::from)
            .collect();
        *self.program_files_directories.lock().unwrap() = dirs;

        let mut install_locations: Vec<String> = Vec::new();
        for x in all_uninstallers {
            for p in [x.install_location(), x.uninstaller_location()] {
                if let Some(p) = p {
                    if !p.is_empty() && !install_locations.iter().any(|y| y == p) {
                        install_locations.push(p.to_string());
                    }
                }
            }
        }
        *self.other_install_locations.lock().unwrap() = install_locations;

        let mut publishers: Vec<String> = Vec::new();
        for x in all_uninstallers {
            let p = x.publisher_trimmed();
            if p.chars().count() > 3 && !publishers.iter().any(|y| y == &p) {
                publishers.push(p);
            }
        }
        *self.other_publishers.lock().unwrap() = publishers;

        let mut names: Vec<String> = Vec::new();
        for x in all_uninstallers {
            let n = x.display_name_trimmed();
            if n.chars().count() > 3 && !names.iter().any(|y| y == &n) {
                names.push(n);
            }
        }
        *self.other_names.lock().unwrap() = names;
    }

    fn find_junk(&self, _target: &Arc<ApplicationUninstallerEntry>) -> Vec<Arc<dyn IJunkResult>> {
        // Called directly by JunkManager, where it does nothing.
        Vec::new()
    }

    fn category_name(&self) -> String {
        localisation::JUNK_PROGRAM_FILES_ORPHANS_GROUP_NAME.to_string()
    }
}

/// `Path.GetExtension`: includes the dot, returns empty when none.
fn extension_of(path: &str) -> String {
    let name = path_tools::get_name(path);
    match name.rfind('.') {
        Some(i) => name[i..].to_string(),
        None => String::new(),
    }
}

/// C# `GetFiles("*", SearchOption.AllDirectories/TopDirectoryOnly)`.
fn collect_files(dir: &Path, recursive: bool) -> std::io::Result<Vec<String>> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(current) = stack.pop() {
        let read_dir = std::fs::read_dir(&current)?;
        for entry in read_dir {
            let entry = entry?;
            let path = entry.path();
            let ft = entry.file_type()?;
            if ft.is_dir() {
                if recursive {
                    stack.push(path);
                }
            } else {
                out.push(path.to_string_lossy().to_string());
            }
        }
    }
    Ok(out)
}
