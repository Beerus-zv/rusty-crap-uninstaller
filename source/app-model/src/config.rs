//! Port of `UninstallTools/UninstallToolsGlobalConfig.cs`.
//!
//! The C# static constructor's results are computed once into a `OnceLock`.
//! Mutable settings (custom program files, scan switches) live in statics that
//! mirror the original auto-properties.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use kloc_tools::native::Csidl;
use kloc_tools::tools::path_tools;
use kloc_tools::tools::windows_tools;
use kloc_tools::tools::machine_type::MachineType;

use crate::known_folders;

/// `QuestionableDirectoryNames`.
pub const QUESTIONABLE_DIRECTORY_NAMES: &[&str] = &[
    "install", "settings", "config", "configuration", "users", "data",
];

/// `DirectoryNameBlacklist`.
pub const DIRECTORY_NAME_BLACKLIST: &[&str] = &[
    "Microsoft",
    "Microsoft Games",
    "Temp",
    "Programs",
    "Common",
    "Common Files",
    "Clients",
    "Downloads",
    "Desktop",
    "Internet Explorer",
    "Windows",
    "Windows NT",
    "Windows Photo Viewer",
    "Windows Mail",
    "Windows Defender",
    "Windows Media Player",
    "Uninstall Information",
    "Reference Assemblies",
    "InstallShield Installation Information",
    "Installer",
    "winsxs",
    "WindowsApps",
    "DirectX",
    "DirectXRedist",
];

struct ConfigData {
    assembly_location: String,
    app_location: String,
    uninstaller_automatizer_path: String,
    uninstaller_automatizer_exists: bool,
    known_folder_list: Vec<String>,
    windows_directory: String,
    stock_program_files: Vec<String>,
    junk_search_dirs: Vec<String>,
    app_info_cache_path: String,
    pf32: String,
    pf64: Option<String>,
    downloads_dir: Option<String>,
}

impl ConfigData {
    fn init() -> Self {
        let assembly_location = assembly_location();
        let mut app_dir = std::path::PathBuf::from(&assembly_location);
        if let Some(name) = app_dir.file_name().and_then(|n| n.to_str()) {
            if name.starts_with("win-x") {
                if let Some(parent) = app_dir.parent() {
                    app_dir = parent.to_path_buf();
                }
            }
        }
        let app_location = app_dir.to_string_lossy().to_string();

        let uninstaller_automatizer_path = combine_path(&assembly_location, "RcuUninstallerAutomatizer.exe");
        let uninstaller_automatizer_exists = Path::new(&uninstaller_automatizer_path).is_file();

        let mut all_known_folders: Vec<String> = Vec::new();
        for csidl in Csidl::ALL {
            let path = windows_tools::get_environment_path(*csidl);
            if path.trim().is_empty() {
                continue;
            }
            if let Some(full) = full_path(&path) {
                push_distinct_ignore_case(&mut all_known_folders, full);
            }
        }

        let downloads_dir = known_folders::get_downloads_path().and_then(|p| full_path(&p));
        if let Some(d) = &downloads_dir {
            push_distinct_ignore_case(&mut all_known_folders, d.clone());
        }

        let windows_directory = windows_tools::get_environment_path(Csidl::Windows);

        let mut stock_program_files: Vec<String> = Vec::new();
        push_distinct_exact(
            &mut stock_program_files,
            windows_tools::get_environment_path(Csidl::ProgramFiles),
        );
        push_distinct_exact(&mut stock_program_files, windows_tools::get_program_files_x86_path());

        // JunkSearchDirs
        let local_data = windows_tools::get_environment_path(Csidl::LocalAppdata);
        let mut paths: Vec<String> = Vec::new();
        push_distinct_exact(&mut paths, windows_tools::get_environment_path(Csidl::Programs));
        push_distinct_exact(&mut paths, windows_tools::get_environment_path(Csidl::CommonPrograms));
        push_distinct_exact(&mut paths, windows_tools::get_environment_path(Csidl::Appdata));
        push_distinct_exact(&mut paths, windows_tools::get_environment_path(Csidl::CommonAppdata));
        push_distinct_exact(&mut paths, local_data.clone());

        let trimmed_local = local_data.trim_end_matches(['\\', '/', ' ']);
        if let Some(parent) = get_directory_name(trimmed_local) {
            if !parent.is_empty() {
                let low_dir = combine_path(&parent, "LocalLow");
                if Path::new(&low_dir).is_dir() {
                    push_distinct_exact(&mut paths, low_dir);
                }
            }
        }

        let vs_path = combine_path(&local_data, "VirtualStore");
        if Path::new(&vs_path).is_dir() {
            if let Ok(entries) = std::fs::read_dir(&vs_path) {
                for entry in entries.flatten() {
                    if entry.path().is_dir() {
                        push_distinct_exact(&mut paths, entry.path().to_string_lossy().to_string());
                    }
                }
            }
        }
        let junk_search_dirs = paths;

        let app_info_cache_path = combine_path(&assembly_location, "InfoCache.xml");

        let pf32 = windows_tools::get_program_files_x86_path();
        let pf64_raw = windows_tools::get_environment_path(Csidl::ProgramFiles);
        let pf64 = if pf64_raw.trim().is_empty() || path_tools::paths_equal(&pf32, &pf64_raw) {
            None
        } else {
            Some(pf64_raw)
        };

        Self {
            assembly_location,
            app_location,
            uninstaller_automatizer_path,
            uninstaller_automatizer_exists,
            known_folder_list: all_known_folders,
            windows_directory,
            stock_program_files,
            junk_search_dirs,
            app_info_cache_path,
            pf32,
            pf64,
            downloads_dir,
        }
    }
}

fn data() -> &'static ConfigData {
    static DATA: OnceLock<ConfigData> = OnceLock::new();
    DATA.get_or_init(ConfigData::init)
}

fn assembly_location() -> String {
    let location = match std::env::current_exe() {
        Ok(p) => p.to_string_lossy().to_string(),
        Err(_) => String::new(),
    };
    let lower = location.to_lowercase();
    if lower.contains(".dll") || lower.contains(".exe") {
        path_tools::get_directory(&location)
    } else {
        location
    }
}

fn combine_path(base: &str, child: &str) -> String {
    if base.is_empty() {
        return child.to_string();
    }
    let sep = if base.ends_with('\\') || base.ends_with('/') { "" } else { "\\" };
    format!("{base}{sep}{child}")
}

fn push_distinct_exact(list: &mut Vec<String>, value: String) {
    if !list.iter().any(|x| x == &value) {
        list.push(value);
    }
}

fn push_distinct_ignore_case(list: &mut Vec<String>, value: String) {
    let key = value.to_lowercase();
    if !list.iter().any(|x| x.to_lowercase() == key) {
        list.push(value);
    }
}

/// Best-effort `Path.GetFullPath`: makes the path absolute, reports `None`
/// when the input contains characters .NET rejects (NUL, control chars).
fn full_path(path: &str) -> Option<String> {
    if path.is_empty() || path.chars().any(|c| (c as u32) < 0x20 || c == '\u{7f}') {
        return None;
    }
    let normalized = normalize_path(path);
    let rooted = normalized.starts_with('\\')
        || (normalized.len() >= 3
            && normalized.as_bytes()[1] == b':'
            && normalized.as_bytes()[2] == b'\\');
    if rooted {
        Some(normalized)
    } else {
        let cwd = std::env::current_dir().ok()?.to_string_lossy().to_string();
        Some(normalize_path(&combine_path(&cwd, &normalized)))
    }
}

fn normalize_path(path: &str) -> String {
    let mut p = path.replace('/', "\\");
    // Collapse duplicate separators (but keep a leading UNC prefix minimal).
    while p.contains("\\\\") && !p.starts_with("\\\\") {
        p = p.replace("\\\\", "\\");
    }
    if p.starts_with("\\\\") {
        let rest = p[2..].replace("\\\\", "\\");
        p = format!("\\\\{rest}");
    }
    // Resolve "." and ".." segments textually.
    if p.starts_with("\\\\") {
        // UNC: \\server\share
        let mut parts = p[2..].splitn(3, '\\');
        let server = parts.next().unwrap_or("");
        let share = parts.next().unwrap_or("");
        let rest = parts.next().unwrap_or("");
        let mut out = format!("\\\\{server}\\{share}");
        let mut segments: Vec<&str> = Vec::new();
        for seg in rest.split('\\') {
            match seg {
                "" | "." => {}
                ".." => {
                    segments.pop();
                }
                s => segments.push(s),
            }
        }
        for s in segments {
            out.push('\\');
            out.push_str(s);
        }
        return out;
    } else if p.len() >= 2 && p.as_bytes()[1] == b':' {
        let drive = &p[..2];
        let rest = p[2..].trim_start_matches('\\');
        let mut segments: Vec<&str> = Vec::new();
        for seg in rest.split('\\') {
            match seg {
                "" | "." => {}
                ".." => {
                    segments.pop();
                }
                s => segments.push(s),
            }
        }
        let mut out = format!("{drive}\\");
        out.push_str(&segments.join("\\"));
        out
    } else {
        let rest = p.trim_start_matches('\\');
        let mut segments: Vec<&str> = Vec::new();
        for seg in rest.split('\\') {
            match seg {
                "" | "." => {}
                ".." => {
                    segments.pop();
                }
                s => segments.push(s),
            }
        }
        format!("\\{}", segments.join("\\"))
    }
}

/// `Path.GetDirectoryName` (Windows separators) as observed on .NET 8:
/// trailing separators are trimmed and returned as-is; otherwise the last
/// component is removed. Roots and bare names return `None`/empty.
fn get_directory_name(path: &str) -> Option<String> {
    if path.is_empty() {
        return None;
    }
    let p = path.replace('/', "\\");
    // Root without component.
    if p == "\\" || p == "C:" || (p.len() == 2 && p.ends_with(':')) {
        return None;
    }
    if p.len() == 3 && p.as_bytes()[1] == b':' && p.ends_with('\\') {
        return None;
    }
    if p.ends_with('\\') {
        // Trailing separators are trimmed, returning the path as-is minus them.
        return Some(p.trim_end_matches('\\').to_string());
    }
    match p.rfind('\\') {
        None => None,
        Some(2) if p.as_bytes()[1] == b':' => Some(p[..3].to_string()),
        Some(0) => None,
        Some(i) => Some(p[..i].to_string()),
    }
}

/// Strips the last path component, returning the name (`DirectoryInfo.Name`).
fn directory_name(full_path: &str) -> String {
    if full_path.len() == 3 && full_path.as_bytes()[1] == b':' && full_path.ends_with('\\') {
        return full_path.to_string(); // "C:\"
    }
    let trimmed = full_path.trim_end_matches(['\\', '/']);
    if trimmed.len() == 2 && trimmed.as_bytes()[1] == b':' {
        return full_path.to_string();
    }
    match trimmed.rfind(['\\', '/']) {
        Some(i) => trimmed[i + 1..].to_string(),
        None => trimmed.to_string(),
    }
}

fn invalid_path_chars(path: &str) -> bool {
    path.chars().any(|c| (c as u32) < 0x20 || matches!(c, '"' | '<' | '>' | '|'))
}

// --- Mutable settings -----------------------------------------------------

static CUSTOM_PROGRAM_FILES: Mutex<Option<Vec<String>>> = Mutex::new(None);
static ENABLE_APP_INFO_CACHE: AtomicBool = AtomicBool::new(false);

static AUTO_DETECT_CUSTOM_PROGRAM_FILES: AtomicBool = AtomicBool::new(false);
static AUTO_DETECT_SCAN_REMOVABLE: AtomicBool = AtomicBool::new(false);
static QUIET_AUTOMATIZATION: AtomicBool = AtomicBool::new(false);
static QUIET_AUTOMATIZATION_KILL_STUCK: AtomicBool = AtomicBool::new(false);
static USE_QUIET_UNINSTALL_DAEMON: AtomicBool = AtomicBool::new(false);

static SCAN_REGISTRY: AtomicBool = AtomicBool::new(true);
static SCAN_DRIVES: AtomicBool = AtomicBool::new(true);
static SCAN_PRE_DEFINED: AtomicBool = AtomicBool::new(true);
static SCAN_STEAM: AtomicBool = AtomicBool::new(true);
static SCAN_STORE_APPS: AtomicBool = AtomicBool::new(true);
static SCAN_OCULUS: AtomicBool = AtomicBool::new(true);
static SCAN_WIN_FEATURES: AtomicBool = AtomicBool::new(true);
static SCAN_WIN_UPDATES: AtomicBool = AtomicBool::new(true);
static SCAN_CHOCOLATEY: AtomicBool = AtomicBool::new(true);
static SCAN_SCOOP: AtomicBool = AtomicBool::new(true);

/// `UninstallToolsGlobalConfig` static members.
pub struct UninstallToolsGlobalConfig;

impl UninstallToolsGlobalConfig {
    pub fn assembly_location() -> &'static str {
        &data().assembly_location
    }

    pub fn app_location() -> &'static str {
        &data().app_location
    }

    pub fn uninstaller_automatizer_path() -> &'static str {
        &data().uninstaller_automatizer_path
    }

    pub fn uninstaller_automatizer_exists() -> bool {
        data().uninstaller_automatizer_exists
    }

    pub fn questionable_directory_names() -> &'static [&'static str] {
        QUESTIONABLE_DIRECTORY_NAMES
    }

    pub fn directory_name_blacklist() -> &'static [&'static str] {
        DIRECTORY_NAME_BLACKLIST
    }

    pub fn known_folder_list() -> &'static [String] {
        &data().known_folder_list
    }

    pub fn windows_directory() -> &'static str {
        &data().windows_directory
    }

    pub fn junk_search_dirs() -> &'static [String] {
        &data().junk_search_dirs
    }

    pub fn stock_program_files() -> &'static [String] {
        &data().stock_program_files
    }

    pub fn app_info_cache_path() -> &'static str {
        &data().app_info_cache_path
    }

    pub fn downloads_dir() -> Option<&'static str> {
        data().downloads_dir.as_deref()
    }

    pub fn pf32() -> &'static str {
        &data().pf32
    }

    pub fn pf64() -> Option<&'static str> {
        data().pf64.as_deref()
    }

    pub fn auto_detect_custom_program_files() -> bool {
        AUTO_DETECT_CUSTOM_PROGRAM_FILES.load(Ordering::Relaxed)
    }
    pub fn set_auto_detect_custom_program_files(v: bool) {
        AUTO_DETECT_CUSTOM_PROGRAM_FILES.store(v, Ordering::Relaxed);
    }

    pub fn auto_detect_scan_removable() -> bool {
        AUTO_DETECT_SCAN_REMOVABLE.load(Ordering::Relaxed)
    }
    pub fn set_auto_detect_scan_removable(v: bool) {
        AUTO_DETECT_SCAN_REMOVABLE.store(v, Ordering::Relaxed);
    }

    pub fn custom_program_files() -> Option<Vec<String>> {
        CUSTOM_PROGRAM_FILES.lock().ok().and_then(|g| g.clone())
    }
    pub fn set_custom_program_files(value: Option<Vec<String>>) {
        if let Ok(mut g) = CUSTOM_PROGRAM_FILES.lock() {
            *g = value;
        }
    }

    pub fn quiet_automatization() -> bool {
        QUIET_AUTOMATIZATION.load(Ordering::Relaxed)
    }
    pub fn set_quiet_automatization(v: bool) {
        QUIET_AUTOMATIZATION.store(v, Ordering::Relaxed);
    }

    pub fn quiet_automatization_kill_stuck() -> bool {
        QUIET_AUTOMATIZATION_KILL_STUCK.load(Ordering::Relaxed)
    }
    pub fn set_quiet_automatization_kill_stuck(v: bool) {
        QUIET_AUTOMATIZATION_KILL_STUCK.store(v, Ordering::Relaxed);
    }

    pub fn use_quiet_uninstall_daemon() -> bool {
        USE_QUIET_UNINSTALL_DAEMON.load(Ordering::Relaxed)
    }
    pub fn set_use_quiet_uninstall_daemon(v: bool) {
        USE_QUIET_UNINSTALL_DAEMON.store(v, Ordering::Relaxed);
    }

    /// `EnableAppInfoCache`: true when the factory cache is enabled. The cache
    /// object itself is owned by the engine crate; this crate only tracks the
    /// switch state (minimal state, as agreed for the app-model wave).
    pub fn enable_app_info_cache() -> bool {
        ENABLE_APP_INFO_CACHE.load(Ordering::Relaxed)
    }
    pub fn set_enable_app_info_cache(v: bool) {
        ENABLE_APP_INFO_CACHE.store(v, Ordering::Relaxed);
    }
    pub fn clear_chache() {
        ENABLE_APP_INFO_CACHE.store(false, Ordering::Relaxed);
    }

    pub fn scan_registry() -> bool {
        SCAN_REGISTRY.load(Ordering::Relaxed)
    }
    pub fn set_scan_registry(v: bool) {
        SCAN_REGISTRY.store(v, Ordering::Relaxed);
    }
    pub fn scan_drives() -> bool {
        SCAN_DRIVES.load(Ordering::Relaxed)
    }
    pub fn set_scan_drives(v: bool) {
        SCAN_DRIVES.store(v, Ordering::Relaxed);
    }
    pub fn scan_pre_defined() -> bool {
        SCAN_PRE_DEFINED.load(Ordering::Relaxed)
    }
    pub fn set_scan_pre_defined(v: bool) {
        SCAN_PRE_DEFINED.store(v, Ordering::Relaxed);
    }
    pub fn scan_steam() -> bool {
        SCAN_STEAM.load(Ordering::Relaxed)
    }
    pub fn set_scan_steam(v: bool) {
        SCAN_STEAM.store(v, Ordering::Relaxed);
    }
    pub fn scan_store_apps() -> bool {
        SCAN_STORE_APPS.load(Ordering::Relaxed)
    }
    pub fn set_scan_store_apps(v: bool) {
        SCAN_STORE_APPS.store(v, Ordering::Relaxed);
    }
    pub fn scan_oculus() -> bool {
        SCAN_OCULUS.load(Ordering::Relaxed)
    }
    pub fn set_scan_oculus(v: bool) {
        SCAN_OCULUS.store(v, Ordering::Relaxed);
    }
    pub fn scan_win_features() -> bool {
        SCAN_WIN_FEATURES.load(Ordering::Relaxed)
    }
    pub fn set_scan_win_features(v: bool) {
        SCAN_WIN_FEATURES.store(v, Ordering::Relaxed);
    }
    pub fn scan_win_updates() -> bool {
        SCAN_WIN_UPDATES.load(Ordering::Relaxed)
    }
    pub fn set_scan_win_updates(v: bool) {
        SCAN_WIN_UPDATES.store(v, Ordering::Relaxed);
    }
    pub fn scan_chocolatey() -> bool {
        SCAN_CHOCOLATEY.load(Ordering::Relaxed)
    }
    pub fn set_scan_chocolatey(v: bool) {
        SCAN_CHOCOLATEY.store(v, Ordering::Relaxed);
    }
    pub fn scan_scoop() -> bool {
        SCAN_SCOOP.load(Ordering::Relaxed)
    }
    pub fn set_scan_scoop(v: bool) {
        SCAN_SCOOP.store(v, Ordering::Relaxed);
    }

    /// `GetAllProgramFiles`: stock dirs, or stock + custom when custom entries
    /// are configured.
    pub fn get_all_program_files() -> Vec<String> {
        let stock = data().stock_program_files.clone();
        match Self::custom_program_files() {
            None => stock,
            Some(custom) if custom.is_empty() => stock,
            Some(custom) => {
                let mut out = stock;
                out.extend(custom);
                out
            }
        }
    }

    /// `GetProgramFilesDirectories(bool includeUserDirectories)`: returns the
    /// existing program file directories as full paths.
    pub fn get_program_files_directories(include_user_directories: bool) -> Vec<String> {
        let cfg = data();
        let mut candidates: Vec<String> = vec![cfg.pf32.clone()];
        if let Some(pf64) = &cfg.pf64 {
            candidates.push(pf64.clone());
        }
        if include_user_directories {
            if let Some(custom) = Self::custom_program_files() {
                for x in custom {
                    if !candidates.iter().any(|y| path_tools::paths_equal(&x, y)) {
                        candidates.push(x);
                    }
                }
            }
        }
        candidates.push(combine_path(
            &windows_tools::get_environment_path(Csidl::Appdata),
            "Programs",
        ));
        candidates.push(combine_path(
            &windows_tools::get_environment_path(Csidl::LocalAppdata),
            "Programs",
        ));
        candidates.push(combine_path(
            &windows_tools::get_environment_path(Csidl::CommonAppdata),
            "Programs",
        ));

        candidates
            .into_iter()
            .filter(|directory| Path::new(directory).is_dir())
            .collect()
    }

    /// `IsPathInsideProgramFiles`.
    pub fn is_path_inside_program_files(full_path: &str) -> MachineType {
        let cfg = data();
        let lower = full_path.to_lowercase();
        if lower.starts_with(&cfg.pf32.to_lowercase()) {
            return MachineType::X86;
        }
        if let Some(pf64) = &cfg.pf64 {
            if lower.starts_with(&pf64.to_lowercase()) {
                return MachineType::X64;
            }
        }
        MachineType::Unknown
    }

    /// `IsKnownFolder(string)`.
    pub fn is_known_folder(item_parent_path: &str) -> bool {
        data()
            .known_folder_list
            .iter()
            .any(|y| path_tools::paths_equal(y, item_parent_path))
    }

    /// `IsSystemDirectory(string installLocation)`.
    ///
    /// Empty input is `false`. Paths the `DirectoryInfo` constructor rejects
    /// are treated as no-touch (`true`), matching the ArgumentException catch.
    /// A missing directory has `Attributes == (FileAttributes)(-1)` in .NET,
    /// which includes the System bit, so it is also treated as system.
    pub fn is_system_directory(install_location: &str) -> bool {
        if install_location.is_empty() {
            return false;
        }
        if invalid_path_chars(install_location) {
            return true;
        }
        let full = match full_path(install_location) {
            Some(f) if f.chars().count() < 260 => f,
            _ => return true,
        };
        let attrs_system = match std::fs::metadata(&full) {
            Ok(meta) => {
                #[cfg(windows)]
                {
                    use std::os::windows::fs::MetadataExt;
                    (meta.file_attributes() & 0x4) != 0
                }
                #[cfg(not(windows))]
                {
                    let _ = meta;
                    false
                }
            }
            // Missing path -> .NET Attributes == -1 -> System bit is set.
            Err(_) => true,
        };
        if attrs_system {
            return true;
        }
        let cfg = data();
        let lower_full = full.to_lowercase();
        if !cfg.windows_directory.is_empty()
            && lower_full.starts_with(&cfg.windows_directory.to_lowercase())
        {
            return true;
        }
        if let Some(downloads) = &cfg.downloads_dir {
            if lower_full.starts_with(&downloads.to_lowercase()) {
                return true;
            }
        }
        let name = directory_name(&full).to_lowercase();
        DIRECTORY_NAME_BLACKLIST
            .iter()
            .any(|y| y.to_lowercase() == name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stock_program_files_and_known_folders() {
        let pf = UninstallToolsGlobalConfig::stock_program_files();
        assert!(!pf.is_empty());
        let known = UninstallToolsGlobalConfig::known_folder_list();
        assert!(!known.is_empty());
        assert!(UninstallToolsGlobalConfig::is_known_folder(
            UninstallToolsGlobalConfig::windows_directory()
        ));
    }

    #[test]
    fn system_directory_checks() {
        assert!(!UninstallToolsGlobalConfig::is_system_directory(""));
        assert!(UninstallToolsGlobalConfig::is_system_directory("C:\\Windows\\Temp"));
        assert!(UninstallToolsGlobalConfig::is_system_directory("C:\\Windows"));
        assert!(UninstallToolsGlobalConfig::is_system_directory("C:\\WindowsServer"));
        // Missing directories have Attributes == -1 in .NET -> treated as system.
        assert!(UninstallToolsGlobalConfig::is_system_directory(
            "C:\\definitely_missing_dir_xyz_bcu"
        ));
        assert!(UninstallToolsGlobalConfig::is_system_directory("C:\\bad\u{1}path"));
        // Existing non-system directory (the temp dir itself is blacklisted by
        // name, so probe a child directory with an ordinary name).
        let probe = std::env::temp_dir().join("bcu_system_dir_probe");
        std::fs::create_dir_all(&probe).unwrap();
        assert!(!UninstallToolsGlobalConfig::is_system_directory(
            &probe.to_string_lossy()
        ));
        let _ = std::fs::remove_dir(&probe);
        assert!(UninstallToolsGlobalConfig::is_system_directory(
            &std::env::temp_dir().to_string_lossy()
        ));
        // Blacklisted folder name.
        assert!(UninstallToolsGlobalConfig::is_system_directory("C:\\ProgramData\\Temp"));
    }

    #[test]
    fn program_files_machine_type() {
        let pf64 = UninstallToolsGlobalConfig::pf64().map(|s| s.to_string());
        let pf32 = UninstallToolsGlobalConfig::pf32().to_string();
        assert_eq!(
            UninstallToolsGlobalConfig::is_path_inside_program_files(&format!("{pf32}\\Foo")),
            MachineType::X86
        );
        if let Some(pf64) = pf64 {
            assert_eq!(
                UninstallToolsGlobalConfig::is_path_inside_program_files(&format!("{pf64}\\Foo")),
                MachineType::X64
            );
        }
        assert_eq!(
            UninstallToolsGlobalConfig::is_path_inside_program_files("C:\\Nowhere\\Foo"),
            MachineType::Unknown
        );
    }

    #[test]
    fn directory_name_matches_dotnet() {
        assert_eq!(get_directory_name("C:\\a\\b\\c").as_deref(), Some("C:\\a\\b"));
        assert_eq!(get_directory_name("C:\\a\\b\\").as_deref(), Some("C:\\a\\b"));
        assert_eq!(get_directory_name("C:\\a").as_deref(), Some("C:\\"));
        assert_eq!(get_directory_name("C:\\"), None);
        assert_eq!(get_directory_name("x"), None);
        assert_eq!(directory_name("C:\\Windows\\Temp"), "Temp");
        assert_eq!(directory_name("C:\\"), "C:\\");
    }

    #[test]
    fn custom_program_files_merge() {
        let stock_len = UninstallToolsGlobalConfig::stock_program_files().len();
        UninstallToolsGlobalConfig::set_custom_program_files(None);
        assert_eq!(UninstallToolsGlobalConfig::get_all_program_files().len(), stock_len);
        UninstallToolsGlobalConfig::set_custom_program_files(Some(vec!["D:\\Apps".to_string()]));
        assert_eq!(
            UninstallToolsGlobalConfig::get_all_program_files().len(),
            stock_len + 1
        );
        UninstallToolsGlobalConfig::set_custom_program_files(None);
    }
}
