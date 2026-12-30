//! Port of `UninstallTools/Factory/ScoopFactory.cs`.

use std::path::{Path, PathBuf};
use std::sync::{OnceLock, RwLock};

use app_model::config::UninstallToolsGlobalConfig;
use app_model::entry::ApplicationUninstallerEntry;
use app_model::junk::confidence::ConfidenceRecords;
use app_model::junk::containers::{FileSystemJunk, FsJunkPath, NullJunkCreator};
use app_model::localisation;
use app_model::progress::ListGenerationCallback;
use app_model::uninstaller_type::UninstallerType;
use kloc_tools::native::csidl::Csidl;
use kloc_tools::tools::path_tools;
use kloc_tools::tools::process_start_command::ProcessStartCommand;
use kloc_tools::tools::windows_tools;

use super::application_entry_tools::cleanup_display_version;
use super::factory_tools::{decode_ansi, run_and_capture_stdout};
use super::i_uninstaller_factory::{IIndependantUninstallerFactory, IUninstallerFactory};
use crate::infoadders::app_executables_searcher::AppExecutablesSearcher;
use crate::infoadders::IMissingInfoAdder;

#[derive(Debug, Default, Clone)]
pub struct ScoopPaths {
    scoop_user_path: String,
    scoop_global_path: String,
    script_path: String,
    powershell_path: String,
}

static SCOOP_PATHS: OnceLock<RwLock<ScoopPaths>> = OnceLock::new();

fn scoop_paths() -> &'static RwLock<ScoopPaths> {
    SCOOP_PATHS.get_or_init(|| RwLock::new(ScoopPaths::default()))
}

fn snapshot_paths() -> ScoopPaths {
    scoop_paths().read().map(|g| g.clone()).unwrap_or_default()
}

fn env_path(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

/// `GetScoopInfo`: resolves the Scoop root, script and PowerShell, returning
/// false when `scoop.ps1` or PowerShell cannot be found.
fn get_scoop_info() -> bool {
    let mut paths = snapshot_paths();
    let user_profile_path = windows_tools::get_environment_path(Csidl::Profile);
    paths.scoop_user_path = env_path("SCOOP").unwrap_or_else(|| {
        Path::new(&user_profile_path)
            .join("scoop")
            .to_string_lossy()
            .into_owned()
    });
    paths.scoop_global_path = env_path("SCOOP_GLOBAL").unwrap_or_else(|| {
        Path::new(&windows_tools::get_environment_path(Csidl::CommonAppdata))
            .join("scoop")
            .to_string_lossy()
            .into_owned()
    });

    let _ = try_set_scoop_root_from_shim(&mut paths);
    try_apply_scoop_config_overrides(&mut paths, &user_profile_path);
    update_scoop_script_path(&mut paths);

    let ok = if Path::new(&paths.script_path).is_file() {
        paths.powershell_path =
            path_tools::get_full_path_of_executable("powershell.exe").unwrap_or_default();
        if Path::new(&paths.powershell_path).is_file() {
            true
        } else {
            eprintln!("Detected Scoop program installer, but failed to detect PowerShell");
            false
        }
    } else {
        false
    };
    if let Ok(mut guard) = scoop_paths().write() {
        *guard = paths;
    }
    ok
}

fn update_scoop_script_path(paths: &mut ScoopPaths) {
    paths.script_path = if paths.scoop_user_path.trim().is_empty() {
        String::new()
    } else {
        Path::new(&paths.scoop_user_path)
            .join("shims\\scoop.ps1")
            .to_string_lossy()
            .into_owned()
    };
}

fn try_set_scoop_root_from_shim(paths: &mut ScoopPaths) -> bool {
    for executable_name in ["scoop.cmd", "scoop.ps1"] {
        let Some(command_path) = path_tools::get_full_path_of_executable(executable_name) else {
            continue;
        };
        if command_path.trim().is_empty() {
            continue;
        }
        let Some(shims_directory) = Path::new(&command_path).parent() else {
            continue;
        };
        if shims_directory.as_os_str().is_empty() {
            continue;
        }
        let Some(root_directory) = shims_directory.parent() else {
            continue;
        };
        if root_directory.as_os_str().is_empty() {
            continue;
        }
        let script_path = if executable_name.to_lowercase().ends_with(".ps1") {
            command_path.clone()
        } else {
            root_directory
                .join("shims\\scoop.ps1")
                .to_string_lossy()
                .into_owned()
        };
        if !Path::new(&script_path).is_file() {
            continue;
        }
        paths.scoop_user_path = root_directory.to_string_lossy().into_owned();
        paths.script_path = script_path;
        return true;
    }
    false
}

fn get_scoop_config_candidates(user_profile_path: &str, scoop_user_path: &str) -> Vec<String> {
    let mut out = Vec::new();
    if !scoop_user_path.trim().is_empty() {
        out.push(
            Path::new(scoop_user_path)
                .join("config.json")
                .to_string_lossy()
                .into_owned(),
        );
    }
    if !user_profile_path.trim().is_empty() {
        out.push(
            Path::new(user_profile_path)
                .join(".config\\scoop\\config.json")
                .to_string_lossy()
                .into_owned(),
        );
    }
    out
}

fn expand_env_vars(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '%'
            && let Some(end) = chars[i + 1..].iter().position(|&c| c == '%')
        {
            let name: String = chars[i + 1..i + 1 + end].iter().collect();
            if !name.is_empty() {
                if let Ok(value) = std::env::var(&name) {
                    out.push_str(&value);
                    i += end + 2;
                    continue;
                }
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// `Path.GetFullPath` on an expanded config path.
fn full_path(path: &str) -> Option<String> {
    let expanded = expand_env_vars(path);
    if expanded.is_empty() || expanded.chars().any(|c| (c as u32) < 0x20) {
        return None;
    }
    let normalized = path_tools::normalize_path(Some(expanded.as_str())).ok()?;
    let rooted = normalized.starts_with('\\')
        || (normalized.len() >= 3
            && normalized.as_bytes()[1] == b':'
            && normalized.as_bytes()[2] == b'\\');
    if rooted {
        Some(normalized)
    } else {
        let cwd = std::env::current_dir().ok()?;
        let joined = cwd.join(&expanded).to_string_lossy().into_owned();
        path_tools::normalize_path(Some(joined.as_str())).ok()
    }
}

fn try_apply_scoop_config_overrides(paths: &mut ScoopPaths, user_profile_path: &str) {
    let mut seen: Vec<String> = Vec::new();
    for config_path in get_scoop_config_candidates(user_profile_path, &paths.scoop_user_path) {
        let lower = config_path.to_lowercase();
        if seen.iter().any(|s| s.eq_ignore_ascii_case(&lower)) {
            continue;
        }
        seen.push(lower);
        if !Path::new(&config_path).is_file() {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&config_path) else {
            continue;
        };
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
            continue;
        };
        if let Some(root_path) = value.get("root_path").and_then(|v| v.as_str()) {
            if !root_path.trim().is_empty()
                && let Some(full) = full_path(root_path)
            {
                paths.scoop_user_path = full;
            }
        }
        if let Some(global_path) = value.get("global_path").and_then(|v| v.as_str()) {
            if !global_path.trim().is_empty()
                && let Some(full) = full_path(global_path)
            {
                paths.scoop_global_path = full;
            }
        }
        return;
    }
}

fn make_scoop_command(paths: &ScoopPaths, scoop_args: &str) -> ProcessStartCommand {
    ProcessStartCommand::with_args(
        &paths.powershell_path,
        format!(
            "-NoProfile -ex unrestricted \"{}\" {}",
            paths.script_path, scoop_args
        ),
    )
}

fn run_scoop_command(paths: &ScoopPaths, scoop_args: &str) -> String {
    let command = make_scoop_command(paths, scoop_args);
    match run_and_capture_stdout(&command.file_name, &command.arguments) {
        Some((bytes, _)) => decode_ansi(&bytes),
        None => String::new(),
    }
}

fn json_str<'a>(value: &'a serde_json::Value, key: &str) -> Option<&'a str> {
    value
        .get(key)
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
}

/// Deserialize one `DateTimeOffset` as PowerShell's `ConvertTo-Json` renders
/// it (`\/Date(ms)\/` or ISO 8601). Returns local date/time fields.
fn parse_scoop_datetime(value: &serde_json::Value) -> Option<app_model::date_time::DateTimeValue> {
    let text = value.as_str()?;
    let ticks = if let Some(rest) = text.strip_prefix("/Date(") {
        let rest = rest.strip_suffix('/').unwrap_or(rest);
        let rest = rest.strip_suffix(')').unwrap_or(rest);
        let (millis, offset_minutes) = match rest.split_once('+') {
            Some((m, off)) => {
                let sign = 1i64;
                let trim = off.trim_end_matches(')');
                let minutes = trim.parse::<i64>().ok().map(|m| m * sign).unwrap_or(0);
                (m.parse::<i64>().ok()?, minutes)
            }
            None => match rest.split_once('-') {
                Some((m, off)) => {
                    let trim = off.trim_end_matches(')');
                    let minutes = trim.parse::<i64>().ok().map(|m| -m).unwrap_or(0);
                    (m.parse::<i64>().ok()?, minutes)
                }
                None => (rest.parse::<i64>().ok()?, 0),
            },
        };
        let unix_ticks = (millis + offset_minutes * 60_000) * 10_000;
        unix_ticks + 621_355_968_000_000_000i64
    } else {
        let parsed = app_model::date_time::DateTimeValue::parse(text)?;
        return Some(parsed);
    };
    Some(app_model::date_time::DateTimeValue::from_ticks(ticks))
}

/// `DynamicStringArrayConverter` input: string or array of strings.
fn dynamic_string_array(value: Option<&serde_json::Value>) -> Option<Vec<String>> {
    match value? {
        serde_json::Value::String(s) => Some(vec![s.clone()]),
        serde_json::Value::Array(items) => Some(
            items
                .iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect(),
        ),
        _ => None,
    }
}

/// `manifest.Architecture?[install.Architecture]?.Shortcuts ?? manifest.Shortcuts`.
fn manifest_shortcuts(
    manifest: &serde_json::Value,
    architecture_key: &str,
) -> Option<Vec<Vec<String>>> {
    let arch_value = manifest
        .get("architecture")
        .and_then(|a| a.get(architecture_key))
        .and_then(|a| a.get("shortcuts"))
        .or_else(|| manifest.get("shortcuts"));
    let arr = arch_value?.as_array()?;
    Some(
        arr.iter()
            .filter_map(|row| {
                row.as_array().map(|cells| {
                    cells
                        .iter()
                        .filter_map(|c| c.as_str().map(str::to_string))
                        .collect::<Vec<String>>()
                })
            })
            .filter(|row| !row.is_empty())
            .collect(),
    )
}

fn manifest_architecture_field(
    manifest: &serde_json::Value,
    architecture_key: &str,
    field: &str,
    fallback: Option<&serde_json::Value>,
) -> Option<Vec<String>> {
    let arch_value = manifest
        .get("architecture")
        .and_then(|a| a.get(architecture_key))
        .and_then(|a| a.get(field))
        .or(fallback);
    dynamic_string_array(arch_value)
}

fn load_icon_for_path(path: &str) -> Option<app_model::icon::IconBitmap> {
    if path.to_lowercase().ends_with(".ico") {
        crate::win::icon::try_extract_associated_icon(Some(path))
    } else {
        crate::win::icon::try_extract_associated_icon(Some(path))
    }
}

pub struct ScoopFactory;

impl ScoopFactory {
    /// `RunScoopCommand` with explicit paths (used by tests too).
    pub fn run_scoop_export(paths: &ScoopPaths) -> String {
        run_scoop_command(paths, "export")
    }

    /// `ScoopFactory.CreateUninstallerEntry(name, version, isGlobal, searcher)`.
    pub fn create_uninstaller_entry(
        name: &str,
        version: Option<&str>,
        is_global: bool,
        paths: &ScoopPaths,
        searcher: &AppExecutablesSearcher,
    ) -> ApplicationUninstallerEntry {
        let mut entry = ApplicationUninstallerEntry::new();
        entry.set_raw_display_name(Some(name));
        entry.display_version = cleanup_display_version(version);
        entry.set_rating_id(Some(&format!("Scoop {name}")));

        let base = if is_global {
            &paths.scoop_global_path
        } else {
            &paths.scoop_user_path
        };
        let install_dir = PathBuf::from(base).join("apps").join(name);
        if install_dir.is_dir() {
            let mut executables: Vec<String> = Vec::new();
            let mut current_dir = install_dir.join("current");

            let install_json_path = current_dir.join("install.json");
            let manifest_json_path = current_dir.join("manifest.json");
            if let (Ok(install_text), Ok(manifest_text)) = (
                std::fs::read_to_string(&install_json_path),
                std::fs::read_to_string(&manifest_json_path),
            ) {
                if let (Ok(install), Ok(manifest)) = (
                    serde_json::from_str::<serde_json::Value>(&install_text),
                    serde_json::from_str::<serde_json::Value>(&manifest_text),
                ) {
                    if let Some(homepage) = json_str(&manifest, "homepage") {
                        entry.about_url = Some(homepage.to_string());
                    }
                    let architecture = json_str(&install, "architecture").unwrap_or("");
                    let arch_name = architecture.to_string();

                    if let Some(shortcuts) = manifest_shortcuts(&manifest, &arch_name) {
                        let files: Vec<String> = {
                            let mut seen: Vec<String> = Vec::new();
                            for cells in &shortcuts {
                                if let Some(first) = cells.first() {
                                    let p = current_dir.join(first);
                                    if p.is_file() {
                                        if let Ok(full) = std::fs::canonicalize(&p) {
                                            let full_str = full.to_string_lossy().into_owned();
                                            if !seen
                                                .iter()
                                                .any(|x| x.eq_ignore_ascii_case(&full_str))
                                            {
                                                seen.push(full_str);
                                            }
                                        }
                                    }
                                }
                            }
                            seen
                        };

                        for f in &files {
                            if f.to_lowercase().ends_with(".exe")
                                || f.to_lowercase().ends_with(".cmd")
                            {
                                executables.push(f.clone());
                            }
                        }

                        let mut potential_icons: Vec<String> = files
                            .iter()
                            .filter(|x| x.to_lowercase().ends_with(".ico"))
                            .cloned()
                            .collect();
                        potential_icons.extend(
                            files
                                .iter()
                                .filter(|x| x.to_lowercase().ends_with(".exe"))
                                .cloned(),
                        );
                        for potential_icon in &potential_icons {
                            match load_icon_for_path(potential_icon) {
                                Some(icon) if !icon.is_empty() => {
                                    entry.icon_bitmap = Some(icon);
                                    break;
                                }
                                _ => {
                                    println!(
                                        "Failed to get icon for [{name}] from [{potential_icon}]"
                                    );
                                }
                            }
                        }
                    }

                    if let Some(bin) =
                        manifest_architecture_field(&manifest, &arch_name, "bin", manifest.get("bin"))
                    {
                        for b in bin {
                            let p = install_dir.join("current").join(&b);
                            if p.is_file() {
                                let full_str = std::fs::canonicalize(&p)
                                    .map(|p| p.to_string_lossy().into_owned())
                                    .unwrap_or_else(|_| p.to_string_lossy().into_owned());
                                let lower = full_str.to_lowercase();
                                if !executables
                                    .iter()
                                    .any(|x| x.eq_ignore_ascii_case(&full_str))
                                    && (lower.ends_with(".exe") || lower.ends_with(".cmd"))
                                {
                                    executables.push(full_str);
                                }
                            }
                        }
                    }

                    if let Some(env) = manifest_architecture_field(
                        &manifest,
                        &arch_name,
                        "env_add_path",
                        manifest.get("env_add_path"),
                    ) {
                        if !env.is_empty() {
                            current_dir = current_dir.join(&env[0]);
                        }
                    }
                }
            }

            if !executables.is_empty() {
                entry.sorted_executables = Some(executables);
            } else {
                entry.set_install_location(Some(&current_dir.to_string_lossy()));
                searcher.add_missing_information(&mut entry);
            }

            entry.set_install_location(Some(&install_dir.to_string_lossy()));
        }

        entry.uninstaller_kind = UninstallerType::PowerShell;
        let args = format!(
            "uninstall {}{}",
            name,
            if is_global { " --global" } else { "" }
        );
        entry.set_uninstall_string(Some(&make_scoop_command(paths, &args).to_string()));

        entry
    }

    /// Build entries from the `export` command output. Returns `Err` for the
    /// corrupted-JSON case that C# reports as `InvalidDataException`.
    pub fn entries_from_export(
        result: &str,
        paths: &ScoopPaths,
    ) -> Result<Vec<ApplicationUninstallerEntry>, String> {
        let mut out = Vec::new();
        let searcher = AppExecutablesSearcher;
        let parsed = serde_json::from_str::<serde_json::Value>(result);
        match parsed {
            Ok(value) if value.get("apps").map(|a| a.is_array()).unwrap_or(false) => {
                let apps = value.get("apps").and_then(|a| a.as_array()).cloned().unwrap_or_default();
                for app in apps {
                    let Some(name) = json_str(&app, "name") else {
                        continue;
                    };
                    let version = json_str(&app, "version");
                    let is_public = json_str(&app, "info")
                        .map(|i| i.to_lowercase().contains("global install"))
                        .unwrap_or(false);
                    let mut entry =
                        Self::create_uninstaller_entry(name, version, is_public, paths, &searcher);
                    if let Some(updated) = app.get("updated")
                        && let Some(dt) = parse_scoop_datetime(updated)
                    {
                        entry.install_date = dt;
                    }
                    out.push(entry);
                }
                Ok(out)
            }
            other => {
                let error_text = match other {
                    Ok(_) => "missing apps array".to_string(),
                    Err(e) => e.to_string(),
                };
                let lines: Vec<&str> = kloc_tools::string_tools::new_line_chars()
                    .iter()
                    .flat_map(|sep| result.split(*sep))
                    .filter(|s| !s.is_empty())
                    .collect();
                // Match C# `Split(NewLineChars, RemoveEmptyEntries)` semantics:
                // split in order on the first matching separator of each run.
                let app_entries = split_newline_chars(result);
                let _ = lines;
                for str_ in app_entries {
                    let str_ = str_.trim();
                    let mut name = str_.to_string();
                    let mut version: Option<String> = None;
                    let mut is_global = false;
                    if let Some(space_index) = str_.find(' ') {
                        if space_index > 0 {
                            name = str_[..space_index].to_string();
                            if let Some(start_index) = str_.find("(v:") {
                                if start_index > 0 {
                                    let ver_end_index = str_[start_index..]
                                        .find(')')
                                        .map(|i| i + start_index);
                                    let start = (start_index + 3).min(str_.len().saturating_sub(1));
                                    if let Some(end) = ver_end_index {
                                        if end > start_index + 3 {
                                            let v = &str_[start.min(end)..end];
                                            if !v.is_empty() {
                                                version = Some(v.to_string());
                                            }
                                        }
                                    }
                                }
                            }
                            if str_[space_index..].contains("*global*") {
                                is_global = true;
                            }
                        }
                    }
                    if name == "\"apps\":" || name == "\"buckets\":" {
                        return Err(format!(
                            "Scoop export is in unkown or invalid format! Try updating Scoop and try again.\n\nContents:\n{result}\nJsonException: {error_text}"
                        ));
                    }
                    out.push(Self::create_uninstaller_entry(
                        &name,
                        version.as_deref(),
                        is_global,
                        paths,
                        &searcher,
                    ));
                }
                Ok(out)
            }
        }
    }

    /// `GetUninstallerEntries` separated for the tests that feed export text.
    pub fn get_uninstaller_entries_from_info(&self) -> Vec<ApplicationUninstallerEntry> {
        let mut results: Vec<ApplicationUninstallerEntry> = Vec::new();
        if !get_scoop_info() {
            return results;
        }
        let paths = snapshot_paths();

        let mut scoop_entry = ApplicationUninstallerEntry::new();
        scoop_entry.set_raw_display_name(Some("Scoop"));
        scoop_entry.comment = Some("Automated program installer".to_string());
        scoop_entry.about_url = Some("https://github.com/ScoopInstaller/Scoop".to_string());
        scoop_entry.set_install_location(Some(&paths.scoop_user_path));
        scoop_entry.is_orphaned = false;
        scoop_entry.set_rating_id(Some("Scoop"));

        if !paths.scoop_global_path.trim().is_empty() {
            let junk = FileSystemJunk::new(
                FsJunkPath::Directory(paths.scoop_global_path.clone()),
                Some(std::sync::Arc::new(scoop_entry.clone())),
                std::sync::Arc::new(NullJunkCreator),
            );
            junk.base
                .confidence
                .add_record(ConfidenceRecords::EXPLICIT_CONNECTION);
            junk.base.confidence.add(4);
            scoop_entry.additional_junk.push(std::sync::Arc::new(junk));
        }
        scoop_entry.set_uninstall_string(Some(
            &make_scoop_command(&paths, "uninstall scoop").to_string(),
        ));
        scoop_entry.uninstaller_kind = UninstallerType::PowerShell;
        results.push(scoop_entry);

        let result = run_scoop_command(&paths, "export");
        if result.is_empty() {
            return results;
        }
        match Self::entries_from_export(&result, &paths) {
            Ok(entries) => results.extend(entries),
            Err(_) => {
                // C# lets the InvalidDataException escape to `GetMiscUninstallerEntries`
                // which logs it; stop adding entries.
            }
        }
        results
    }

    pub fn default_paths() -> ScoopPaths {
        snapshot_paths()
    }
}

/// `.NET` `String.Split(string[] separators, RemoveEmptyEntries)` scans for
/// the earliest separator at each position; `StringTools.NewLineChars` order
/// is `\n`, `\r`, `\r\n`. Because `\n` comes first, `\r\n` is effectively split
/// on `\n` and the `\r` is then also a separator. This helper reproduces that
/// scan result: split on any of `\r`, `\n`, dropping empty items.
fn split_newline_chars(text: &str) -> Vec<&str> {
    text.split(['\n', '\r'])
        .filter(|s| !s.is_empty())
        .collect()
}

impl IUninstallerFactory for ScoopFactory {
    fn get_uninstaller_entries(
        &self,
        _progress_callback: Option<&ListGenerationCallback>,
    ) -> Vec<ApplicationUninstallerEntry> {
        self.get_uninstaller_entries_from_info()
    }
}

impl IIndependantUninstallerFactory for ScoopFactory {
    fn is_enabled(&self) -> bool {
        UninstallToolsGlobalConfig::scan_scoop()
    }

    fn display_name(&self) -> String {
        localisation::PROGRESS_APP_STORES_SCOOP.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_paths() -> ScoopPaths {
        ScoopPaths {
            scoop_user_path: "C:\\Users\\x\\scoop".to_string(),
            scoop_global_path: "C:\\ProgramData\\scoop".to_string(),
            script_path: "C:\\Users\\x\\scoop\\shims\\scoop.ps1".to_string(),
            powershell_path: "C:\\Windows\\System32\\WindowsPowerShell\\v1.0\\powershell.exe"
                .to_string(),
        }
    }

    #[test]
    fn text_export_parses_name_version_global() {
        let text = "7zip (v:24.08) *global* [main]\r\ngit (v:2.45.0) [main]\r\n";
        let entries = ScoopFactory::entries_from_export(text, &test_paths()).unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].raw_display_name(), Some("7zip"));
        assert_eq!(entries[0].display_version.as_deref(), Some("24.08"));
        assert_eq!(entries[1].raw_display_name(), Some("git"));
        assert_eq!(entries[1].display_version.as_deref(), Some("2.45.0"));
        assert!(entries[0].rating_id().unwrap() == "Scoop 7zip");
        assert!(entries[0].uninstall_string().contains("uninstall 7zip --global"));
        assert!(entries[1].uninstall_string().contains("uninstall git"));
        assert!(!entries[1].uninstall_string().contains("--global"));
    }

    #[test]
    fn corrupted_json_detected() {
        let text = "\"apps\": [\r\n";
        let err = ScoopFactory::entries_from_export(text, &test_paths()).unwrap_err();
        assert!(err.contains("Scoop export is in unkown or invalid format!"));
    }

    #[test]
    fn json_export_parses_apps() {
        let text = r#"{"apps":[{"name":"ripgrep","version":"14.1.1","source":"main","updated":"/Date(1700000000000)/","info":"Global install"},{"name":"fd","version":"10.1.0","source":"main","updated":"2024-01-02T03:04:05+00:00","info":""}]}"#;
        let entries = ScoopFactory::entries_from_export(text, &test_paths()).unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].raw_display_name(), Some("ripgrep"));
        assert!(entries[0].uninstall_string().contains("--global"));
        assert!(!entries[1].uninstall_string().contains("--global"));
        assert!(!entries[0].install_date.is_min_value());
    }

    #[test]
    fn env_expansion_and_datetime() {
        let expanded = expand_env_vars("%ProgramFiles%\\x");
        assert!(!expanded.contains('%'));
    }
}
