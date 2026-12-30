//! Port of `UninstallTools/Junk/Containers/*` (excluding `StartupJunkNode`,
//! which lives in `engine` because it needs startup entry behaviour).

use std::fmt::Debug;
use std::path::Path;
use std::sync::Arc;

use kloc_tools::extensions::registry_key_ext::get_string_safe_from_str;
use kloc_tools::tools::path_tools;
use kloc_tools::tools::process_start_command::ProcessStartCommand;
use kloc_tools::tools::{registry_tools, windows_tools};

use crate::entry::ApplicationUninstallerEntry;
use crate::junk::confidence::ConfidenceCollection;
use crate::junk::IJunkCreator;
use crate::localisation;

/// Stand-in for the C# `null` junk creator (`RunProcessJunk` is constructed
/// with a null source by factories that only need the recorded command).
#[derive(Debug, Default)]
pub struct NullJunkCreator;

impl IJunkCreator for NullJunkCreator {
    fn setup(&self, _all_uninstallers: &[ApplicationUninstallerEntry]) {}
    fn find_junk(
        &self,
        _target: &Arc<ApplicationUninstallerEntry>,
    ) -> Vec<Arc<dyn IJunkResult>> {
        Vec::new()
    }
    fn category_name(&self) -> String {
        String::new()
    }
}

/// `IJunkResult`.
pub trait IJunkResult: Debug + Send + Sync {
    fn confidence(&self) -> &ConfidenceCollection;
    fn backup(&self, backup_directory: &str) -> Result<(), String>;
    fn delete(&self) -> Result<(), String>;
    fn source(&self) -> &Arc<dyn IJunkCreator>;
    fn application(&self) -> Option<&Arc<ApplicationUninstallerEntry>>;
    fn get_display_name(&self) -> String;
    fn open(&self) -> Result<(), String>;
    fn to_long_string(&self) -> String;
    fn as_any(&self) -> &dyn std::any::Any;
}

/// Shared state of `JunkResultBase`.
#[derive(Debug)]
pub struct JunkResultBase {
    pub application: Option<Arc<ApplicationUninstallerEntry>>,
    pub source: Arc<dyn IJunkCreator>,
    pub confidence: ConfidenceCollection,
}

impl JunkResultBase {
    pub fn new(
        application: Option<Arc<ApplicationUninstallerEntry>>,
        source: Arc<dyn IJunkCreator>,
    ) -> Self {
        Self {
            application,
            source,
            confidence: ConfidenceCollection::new(),
        }
    }

    /// `ToLongString`: `"{Application} - Confidence: {level} - {display}"`.
    pub fn to_long_string(&self, display_name: &str) -> String {
        let app = self
            .application
            .as_ref()
            .map(|a| a.to_display_string())
            .unwrap_or_default();
        format!(
            "{} - {}: {} - {}",
            app,
            localisation::JUNK_REMOVER_CONFIDENCE,
            self.confidence.get_confidence().enum_name(),
            display_name
        )
    }

    /// `CreateBackupDirectory`: combine + SanitizeFileName(DisplayName) + CreateDirectory.
    pub fn create_backup_directory(&self, parent: &str) -> Result<String, String> {
        let app_name = self
            .application
            .as_ref()
            .map(|a| a.display_name())
            .unwrap_or_default();
        let p = Path::new(parent)
            .join(path_tools::sanitize_file_name(&app_name))
            .to_string_lossy()
            .to_string();
        std::fs::create_dir_all(&p).map_err(|e| e.to_string())?;
        Ok(p)
    }
}

/// `IJunkResult.ToString`: `"{TypeName} - {GetDisplayName()}"`.
pub fn junk_to_string(type_name: &str, display_name: &str) -> String {
    format!("{} - {}", type_name, display_name)
}

/// `FileSystemJunk.Path` — C# `FileSystemInfo` is either a `FileInfo` or
/// `DirectoryInfo`; the distinction controls recycle deletion and `Exists`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FsJunkPath {
    File(String),
    Directory(String),
}

impl FsJunkPath {
    pub fn full_name(&self) -> &str {
        match self {
            FsJunkPath::File(p) | FsJunkPath::Directory(p) => p,
        }
    }
}

/// `FileSystemJunk`.
#[derive(Debug)]
pub struct FileSystemJunk {
    pub base: JunkResultBase,
    pub path: FsJunkPath,
}

impl FileSystemJunk {
    pub fn new(
        path: FsJunkPath,
        application: Option<Arc<ApplicationUninstallerEntry>>,
        source: Arc<dyn IJunkCreator>,
    ) -> Self {
        Self {
            base: JunkResultBase::new(application, source),
            path,
        }
    }
}

impl IJunkResult for FileSystemJunk {
    fn confidence(&self) -> &ConfidenceCollection {
        &self.base.confidence
    }

    fn backup(&self, _backup_directory: &str) -> Result<(), String> {
        // Items are deleted to the recycle bin.
        Ok(())
    }

    fn delete(&self) -> Result<(), String> {
        recycle_to_bin(self.path.full_name())
    }

    fn source(&self) -> &Arc<dyn IJunkCreator> {
        &self.base.source
    }

    fn application(&self) -> Option<&Arc<ApplicationUninstallerEntry>> {
        self.base.application.as_ref()
    }

    fn get_display_name(&self) -> String {
        self.path.full_name().to_string()
    }

    fn open(&self) -> Result<(), String> {
        if Path::new(self.path.full_name()).exists() {
            windows_tools::open_explorer_focused_on_object(self.path.full_name())
                .map_err(|e| e.to_string())
        } else {
            Err(format!(
                "FileNotFoundException: {}",
                self.path.full_name()
            ))
        }
    }

    fn to_long_string(&self) -> String {
        self.base.to_long_string(&self.get_display_name())
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl std::fmt::Display for FileSystemJunk {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&junk_to_string("FileSystemJunk", &self.get_display_name()))
    }
}

/// `Microsoft.VisualBasic.FileIO.FileSystem.DeleteFile/DeleteDirectory` with
/// `RecycleOption.SendToRecycleBin` — SHFileOperation with FOF_ALLOWUNDO.
fn recycle_to_bin(path: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows::core::PCWSTR;
        use windows::Win32::UI::Shell::{
            SHFileOperationW, SHFILEOPSTRUCTW, FOF_ALLOWUNDO, FOF_NOCONFIRMATION,
            FOF_NOERRORUI, FOF_SILENT, FO_DELETE,
        };

        let mut wide: Vec<u16> = std::ffi::OsStr::new(path).encode_wide().collect();
        wide.push(0);
        wide.push(0);
        let mut op = SHFILEOPSTRUCTW {
            wFunc: FO_DELETE,
            pFrom: PCWSTR(wide.as_ptr()),
            fFlags: (FOF_ALLOWUNDO.0
                | FOF_NOCONFIRMATION.0
                | FOF_NOERRORUI.0
                | FOF_SILENT.0) as u16,
            ..Default::default()
        };
        let rc = unsafe { SHFileOperationW(&mut op) };
        if rc == 0 && !op.fAnyOperationsAborted.as_bool() {
            Ok(())
        } else {
            Err(format!("FileSystem operation failed with code {rc}"))
        }
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        Err("FileSystem operation failed".to_string())
    }
}

/// `RegistryKeyJunk`.
#[derive(Debug)]
pub struct RegistryKeyJunk {
    pub base: JunkResultBase,
    pub full_reg_key_path: String,
}

fn reg_path_parent(path: &str) -> String {
    match path.rfind('\\') {
        Some(i) => path[..i].to_string(),
        None => String::new(),
    }
}

fn reg_path_name(path: &str) -> String {
    match path.rfind('\\') {
        Some(i) => path[i + 1..].to_string(),
        None => path.to_string(),
    }
}

impl RegistryKeyJunk {
    pub fn new(
        full_reg_key_path: &str,
        application: Option<Arc<ApplicationUninstallerEntry>>,
        source: Arc<dyn IJunkCreator>,
    ) -> Result<Self, String> {
        if full_reg_key_path.is_empty() {
            return Err("ArgumentException: Argument is null or empty (Parameter 'fullRegKeyPath')".into());
        }
        Ok(Self {
            base: JunkResultBase::new(application, source),
            full_reg_key_path: full_reg_key_path
                .trim_end_matches(['\\', '/', ' '])
                .to_string(),
        })
    }

    pub fn reg_key_parent_path(&self) -> String {
        reg_path_parent(&self.full_reg_key_path)
    }

    pub fn reg_key_name(&self) -> String {
        reg_path_name(&self.full_reg_key_path)
    }

    pub fn reg_key_exists(&self) -> bool {
        registry_tools::open_registry_key_read(&self.full_reg_key_path).is_ok()
    }
}

impl IJunkResult for RegistryKeyJunk {
    fn confidence(&self) -> &ConfidenceCollection {
        &self.base.confidence
    }

    fn backup(&self, backup_directory: &str) -> Result<(), String> {
        let file_name = format!(
            "{}.reg",
            path_tools::sanitize_file_name(self.full_reg_key_path.trim_start_matches('\\'))
        );
        let dir = self.base.create_backup_directory(backup_directory)?;
        let path = Path::new(&dir)
            .join(&file_name)
            .to_string_lossy()
            .to_string();
        registry_tools::export_registry_multi(&path, &[self.full_reg_key_path.clone()])
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    fn delete(&self) -> Result<(), String> {
        let parent = self.reg_key_parent_path();
        if let Ok(key) = registry_tools::open_registry_key(&parent, true) {
            key.delete_subkey_all(self.reg_key_name())
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    fn source(&self) -> &Arc<dyn IJunkCreator> {
        &self.base.source
    }

    fn application(&self) -> Option<&Arc<ApplicationUninstallerEntry>> {
        self.base.application.as_ref()
    }

    fn get_display_name(&self) -> String {
        self.full_reg_key_path.clone()
    }

    fn open(&self) -> Result<(), String> {
        if !self.reg_key_exists() {
            return Err(format!(
                "IOException: Key \"{}\" doesn't exist or can't be accessed",
                self.full_reg_key_path
            ));
        }
        registry_tools::open_reg_key_in_regedit(&self.full_reg_key_path).map_err(|e| e.to_string())
    }

    fn to_long_string(&self) -> String {
        self.base.to_long_string(&self.get_display_name())
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl std::fmt::Display for RegistryKeyJunk {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&junk_to_string("RegistryKeyJunk", &self.get_display_name()))
    }
}

/// `RegistryValueJunk` (derives from `RegistryKeyJunk` in C# but overrides
/// backup, delete and display name).
#[derive(Debug)]
pub struct RegistryValueJunk {
    pub base: JunkResultBase,
    pub full_reg_key_path: String,
    pub value_name: String,
    pub display_value_name: Option<String>,
}

impl RegistryValueJunk {
    pub fn new(
        containing_key_path: &str,
        value_name: &str,
        application: Option<Arc<ApplicationUninstallerEntry>>,
        source: Arc<dyn IJunkCreator>,
    ) -> Result<Self, String> {
        if containing_key_path.is_empty() {
            return Err("ArgumentException: Argument is null or empty (Parameter 'fullRegKeyPath')".into());
        }
        Ok(Self {
            base: JunkResultBase::new(application, source),
            full_reg_key_path: containing_key_path
                .trim_end_matches(['\\', '/', ' '])
                .to_string(),
            value_name: value_name.to_string(),
            display_value_name: None,
        })
    }

    pub fn reg_key_exists(&self) -> bool {
        registry_tools::open_registry_key_read(&self.full_reg_key_path).is_ok()
    }
}

impl IJunkResult for RegistryValueJunk {
    fn confidence(&self) -> &ConfidenceCollection {
        &self.base.confidence
    }

    fn backup(&self, backup_directory: &str) -> Result<(), String> {
        use winreg::enums::{REG_EXPAND_SZ, REG_SZ};
        let Ok(key) = registry_tools::open_registry_key_read(&self.full_reg_key_path) else {
            return Err(format!(
                "Key \"{}\" doesn't exist or can't be accessed",
                self.full_reg_key_path
            ));
        };
        let raw = key.get_raw_value(&self.value_name).map_err(|e| e.to_string())?;
        match raw.vtype {
            REG_SZ | REG_EXPAND_SZ => {
                let target_value: String = key.get_value(&self.value_name).map_err(|e| e.to_string())?;
                let target_value = get_string_safe_from_str(Some(&target_value)).unwrap_or_default();
                let dir = self.base.create_backup_directory(backup_directory)?;
                let replaced = format!("{} - {}", self.full_reg_key_path, self.value_name)
                    .trim_start_matches('\\')
                    .replace('.', "_");
                let file_name = format!("{}.reg", path_tools::sanitize_file_name(&replaced));
                let path = Path::new(&dir)
                    .join(&file_name)
                    .to_string_lossy()
                    .to_string();
                registry_tools::export_registry_string_values(
                    &path,
                    &self.full_reg_key_path,
                    &[(self.value_name.clone(), target_value)],
                )
                .map_err(|e| e.to_string())
            }
            _ => Ok(()),
        }
    }

    fn delete(&self) -> Result<(), String> {
        if let Ok(key) = registry_tools::open_registry_key(&self.full_reg_key_path, true) {
            let _ = key.delete_value(&self.value_name);
        }
        Ok(())
    }

    fn source(&self) -> &Arc<dyn IJunkCreator> {
        &self.base.source
    }

    fn application(&self) -> Option<&Arc<ApplicationUninstallerEntry>> {
        self.base.application.as_ref()
    }

    fn get_display_name(&self) -> String {
        format!(
            "{} => {}",
            self.full_reg_key_path,
            self.display_value_name
                .as_deref()
                .unwrap_or(&self.value_name)
        )
    }

    fn open(&self) -> Result<(), String> {
        if !self.reg_key_exists() {
            return Err(format!(
                "IOException: Key \"{}\" doesn't exist or can't be accessed",
                self.full_reg_key_path
            ));
        }
        registry_tools::open_reg_key_in_regedit(&self.full_reg_key_path).map_err(|e| e.to_string())
    }

    fn to_long_string(&self) -> String {
        self.base.to_long_string(&self.get_display_name())
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl std::fmt::Display for RegistryValueJunk {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&junk_to_string("RegistryValueJunk", &self.get_display_name()))
    }
}

/// `RunProcessJunk`.
#[derive(Debug)]
pub struct RunProcessJunk {
    pub base: JunkResultBase,
    pub process_to_start: ProcessStartCommand,
    pub junk_name: String,
}

impl RunProcessJunk {
    pub fn new(
        application: Option<Arc<ApplicationUninstallerEntry>>,
        source: Arc<dyn IJunkCreator>,
        process_to_start: ProcessStartCommand,
        junk_name: &str,
    ) -> Self {
        Self {
            base: JunkResultBase::new(application, source),
            process_to_start,
            junk_name: junk_name.to_string(),
        }
    }
}

impl IJunkResult for RunProcessJunk {
    fn confidence(&self) -> &ConfidenceCollection {
        &self.base.confidence
    }

    fn backup(&self, _backup_directory: &str) -> Result<(), String> {
        Ok(())
    }

    fn delete(&self) -> Result<(), String> {
        // C# catches SystemException and traces; a spawn failure is not fatal.
        let (file, args) = self.process_to_start.to_process_start_info();
        let _ = std::process::Command::new(&file).args([args]).spawn();
        Ok(())
    }

    fn source(&self) -> &Arc<dyn IJunkCreator> {
        &self.base.source
    }

    fn application(&self) -> Option<&Arc<ApplicationUninstallerEntry>> {
        self.base.application.as_ref()
    }

    fn get_display_name(&self) -> String {
        format!("{} ({})", self.junk_name, self.process_to_start)
    }

    fn open(&self) -> Result<(), String> {
        windows_tools::open_explorer_focused_on_object(&self.process_to_start.file_name)
            .map_err(|e| e.to_string())
    }

    fn to_long_string(&self) -> String {
        self.base.to_long_string(&self.get_display_name())
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl std::fmt::Display for RunProcessJunk {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&junk_to_string("RunProcessJunk", &self.get_display_name()))
    }
}
