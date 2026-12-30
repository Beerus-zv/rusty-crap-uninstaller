//! Port of `UninstallTools/Junk/Finders/Registry/*`.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use app_model::config::UninstallToolsGlobalConfig;
use app_model::entry::ApplicationUninstallerEntry;
use app_model::junk::confidence::{
    ConfidenceGenerators, ConfidenceRecord, ConfidenceRecords,
};
use app_model::junk::containers::{
    IJunkResult, RegistryKeyJunk, RegistryValueJunk,
};
use app_model::junk::IJunkCreator;
use app_model::known_folders;
use app_model::localisation;
use app_model::uninstaller_type::UninstallerType;
use kloc_tools::extensions::registry_key_ext::get_string_safe_from_str;
use kloc_tools::extensions::string_ext::{self, Comparison};
use kloc_tools::io::msi_tools;
use kloc_tools::native::csidl::Csidl;
use kloc_tools::tools::{
    guid_tools, path_tools, process_tools, registry_tools, windows_tools,
};
use winreg::enums::{REG_EXPAND_SZ, REG_SZ};
use winreg::RegKey;

use crate::junk::finders_base::*;

const KEY_CU: &str = r"HKEY_CURRENT_USER\SOFTWARE";
const KEY_CU_WOW: &str = r"HKEY_CURRENT_USER\SOFTWARE\Wow6432Node";
const KEY_LM: &str = r"HKEY_LOCAL_MACHINE\SOFTWARE";
const KEY_LM_WOW: &str = r"HKEY_LOCAL_MACHINE\SOFTWARE\Wow6432Node";
const KEY_VIRTUAL_STORE_CU: &str =
    r"HKEY_CURRENT_USER\SOFTWARE\Classes\VirtualStore\MACHINE\SOFTWARE";
const KEY_VIRTUAL_STORE_CU_WOW: &str =
    r"HKEY_CURRENT_USER\SOFTWARE\Classes\VirtualStore\MACHINE\SOFTWARE\Wow6432Node";
const KEY_VIRTUAL_STORE_LM: &str =
    r"HKEY_LOCAL_MACHINE\SOFTWARE\Classes\VirtualStore\MACHINE\SOFTWARE";
const KEY_VIRTUAL_STORE_LM_WOW: &str =
    r"HKEY_LOCAL_MACHINE\SOFTWARE\Classes\VirtualStore\MACHINE\SOFTWARE\Wow6432Node";

/// `key.GetValue(null, null) as string`: returns only REG_SZ / REG_EXPAND_SZ.
fn default_string(key: &RegKey) -> Option<String> {
    let raw = key.get_raw_value("").ok()?;
    if raw.vtype != REG_SZ && raw.vtype != REG_EXPAND_SZ {
        return None;
    }
    let mut units = Vec::with_capacity(raw.bytes.len() / 2);
    for chunk in raw.bytes.chunks_exact(2) {
        units.push(u16::from_le_bytes([chunk[0], chunk[1]]));
    }
    if let Some(pos) = units.iter().position(|&u| u == 0) {
        units.truncate(pos);
    }
    Some(String::from_utf16_lossy(&units))
}

fn open_read(path: &str) -> Option<RegKey> {
    registry_tools::open_registry_key_read(path).ok()
}

fn open_ignore(path: &str) -> Option<RegKey> {
    registry_tools::open_registry_key_ignore_access(path, false)
        .ok()
        .flatten()
}

fn sub_open(key: &RegKey, name: &str) -> Option<RegKey> {
    key.open_subkey(name).ok()
}

fn make_key_junk(
    path: &str,
    target: &Arc<ApplicationUninstallerEntry>,
    source: Arc<dyn IJunkCreator>,
) -> Option<Arc<RegistryKeyJunk>> {
    if path.is_empty() {
        return None;
    }
    RegistryKeyJunk::new(path, Some(target.clone()), source)
        .ok()
        .map(Arc::new)
}

fn make_value_junk(
    key_path: &str,
    value_name: &str,
    target: &Arc<ApplicationUninstallerEntry>,
    source: Arc<dyn IJunkCreator>,
) -> Option<Arc<RegistryValueJunk>> {
    if key_path.is_empty() {
        return None;
    }
    RegistryValueJunk::new(key_path, value_name, Some(target.clone()), source)
        .ok()
        .map(Arc::new)
}

fn contains_char_ic(haystack: &str, needle: &str) -> Option<usize> {
    if needle.is_empty() {
        return Some(0);
    }
    let h = haystack.as_bytes();
    let n = needle.as_bytes();
    if n.len() > h.len() {
        return None;
    }
    (0..=h.len() - n.len()).find(|&i| h[i..i + n.len()].eq_ignore_ascii_case(n))
}

fn all_to_arcs(all: &[ApplicationUninstallerEntry]) -> Vec<Arc<ApplicationUninstallerEntry>> {
    all.iter().cloned().map(Arc::new).collect()
}

// ---------------------------------------------------------------------------
// AppCompatFlagScanner
// ---------------------------------------------------------------------------

/// `AppCompatFlagScanner`.
#[derive(Debug, Default)]
pub struct AppCompatFlagScanner;

impl IJunkCreator for AppCompatFlagScanner {
    fn setup(&self, _all_uninstallers: &[ApplicationUninstallerEntry]) {}

    fn find_junk(&self, target: &Arc<ApplicationUninstallerEntry>) -> Vec<Arc<dyn IJunkResult>> {
        let Some(install_location) = target.install_location() else {
            return Vec::new();
        };
        if install_location.is_empty() {
            return Vec::new();
        }
        const ROOTS: [&str; 2] = [
            r"HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Windows NT\CurrentVersion\AppCompatFlags",
            r"HKEY_CURRENT_USER\SOFTWARE\Microsoft\Windows NT\CurrentVersion\AppCompatFlags",
        ];
        let source = source_of::<AppCompatFlagScanner>();
        let mut out: Vec<Arc<dyn IJunkResult>> = Vec::new();
        for compat in ROOTS {
            for suffix in [r"\Layers", r"\Compatibility Assistant\Store"] {
                let full = format!("{compat}{suffix}");
                let Some(key) = open_read(&full) else { continue };
                for value_name in value_names(&key) {
                    if string_ext::starts_with(
                        &value_name,
                        install_location,
                        Comparison::InvariantIgnoreCase,
                    ) {
                        if let Some(node) =
                            make_value_junk(&full, &value_name, target, source.clone())
                        {
                            node.base
                                .confidence
                                .add_record(ConfidenceRecords::EXPLICIT_CONNECTION);
                            out.push(node as Arc<dyn IJunkResult>);
                        }
                    }
                }
            }
        }
        out
    }

    fn category_name(&self) -> String {
        localisation::JUNK_APP_COMPAT_GROUP_NAME.to_string()
    }
}

// ---------------------------------------------------------------------------
// AudioPolicyConfigScanner
// ---------------------------------------------------------------------------

/// `AudioPolicyConfigScanner`.
#[derive(Debug, Default)]
pub struct AudioPolicyConfigScanner;

impl IJunkCreator for AudioPolicyConfigScanner {
    fn setup(&self, _all_uninstallers: &[ApplicationUninstallerEntry]) {}

    fn find_junk(&self, target: &Arc<ApplicationUninstallerEntry>) -> Vec<Arc<dyn IJunkResult>> {
        let mut out: Vec<Arc<dyn IJunkResult>> = Vec::new();
        let Some(loc) = target.install_location() else {
            return out;
        };
        if loc.is_empty() {
            return out;
        }
        let Some(root) = path_root(loc) else {
            return out;
        };
        let unrooted = if root.chars().count() >= 1 {
            loc.replace(&root, "")
        } else {
            loc.to_string()
        };
        if unrooted.trim().is_empty() {
            return out;
        }
        let full_key = combine(
            KEY_CU,
            r"Microsoft\Internet Explorer\LowRegistry\Audio\PolicyConfig\PropertyStore",
        );
        let Some(key) = open_read(&full_key) else {
            return out;
        };
        let source = source_of::<AudioPolicyConfigScanner>();
        for sub_name in subkey_names(&key) {
            let sub_path = combine(&full_key, &sub_name);
            let Some(sub) = sub_open(&key, &sub_name) else {
                continue;
            };
            if let Some(def_val) = get_string_safe(&sub, None) {
                if string_ext::contains_with(
                    &def_val,
                    &unrooted,
                    Comparison::InvariantIgnoreCase,
                ) {
                    if let Some(node) =
                        make_key_junk(&sub_path, target, source.clone())
                    {
                        node.base
                            .confidence
                            .add_record(ConfidenceRecords::EXPLICIT_CONNECTION);
                        out.push(node as Arc<dyn IJunkResult>);
                    }
                }
            }
        }
        out
    }

    fn category_name(&self) -> String {
        localisation::JUNK_AUDIO_POLICY_GROUP_NAME.to_string()
    }
}

// ---------------------------------------------------------------------------
// DebugTracingScanner
// ---------------------------------------------------------------------------

/// `DebugTracingScanner`.
#[derive(Debug, Default)]
pub struct DebugTracingScanner;

impl IJunkCreator for DebugTracingScanner {
    fn setup(&self, _all_uninstallers: &[ApplicationUninstallerEntry]) {}

    fn find_junk(&self, target: &Arc<ApplicationUninstallerEntry>) -> Vec<Arc<dyn IJunkResult>> {
        let mut out: Vec<Arc<dyn IJunkResult>> = Vec::new();
        let Some(loc) = target.install_location() else {
            return out;
        };
        if loc.is_empty() {
            return out;
        }
        let Some(root) = path_root(loc) else {
            return out;
        };
        let unrooted = if root.chars().count() >= 1 {
            loc.replace(&root, "")
        } else {
            loc.to_string()
        };
        if unrooted.trim().is_empty() {
            return out;
        }
        let full_key = r"HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Tracing";
        let Ok(key) = registry_tools::open_registry_key(full_key, true) else {
            return out;
        };
        let Some(sorted) = &target.sorted_executables else {
            return out;
        };
        let exe_names: Vec<String> = sorted
            .iter()
            .map(|x| name_without_extension(&file_name(x)))
            .collect();

        // Group preserving first-occurrence order (`Enumerable.GroupBy`).
        let mut groups: Vec<(String, Vec<String>)> = Vec::new();
        for name in subkey_names(&key) {
            if !(name.ends_with("_RASAPI32") || name.ends_with("_RASMANCS")) {
                continue;
            }
            let Some(last_us) = name.rfind('_') else { continue };
            if last_us == 0 {
                continue;
            }
            let trimmed = &name[..last_us];
            let idx = match groups.iter().position(|(k, _)| k == trimmed) {
                Some(i) => i,
                None => {
                    groups.push((trimmed.to_string(), Vec::new()));
                    groups.len() - 1
                }
            };
            groups[idx].1.push(name);
        }
        let source = source_of::<DebugTracingScanner>();
        for (trimmed, names) in groups {
            if exe_names
                .iter()
                .any(|x| x.eq_ignore_ascii_case(&trimmed))
            {
                for name in names {
                    if let Some(node) =
                        make_key_junk(&combine(full_key, &name), target, source.clone())
                    {
                        node.base
                            .confidence
                            .add_record(ConfidenceRecords::EXPLICIT_CONNECTION);
                        out.push(node as Arc<dyn IJunkResult>);
                    }
                }
            }
        }
        out
    }

    fn category_name(&self) -> String {
        localisation::JUNK_DEBUG_TRACING_GROUP_NAME.to_string()
    }
}

// ---------------------------------------------------------------------------
// EventLogScanner
// ---------------------------------------------------------------------------

/// `EventLogScanner`.
#[derive(Debug, Default)]
pub struct EventLogScanner {
    all_uninstallers: Mutex<Vec<ApplicationUninstallerEntry>>,
}

impl IJunkCreator for EventLogScanner {
    fn setup(&self, all_uninstallers: &[ApplicationUninstallerEntry]) {
        *self.all_uninstallers.lock().unwrap() = all_uninstallers.to_vec();
    }

    fn find_junk(&self, target: &Arc<ApplicationUninstallerEntry>) -> Vec<Arc<dyn IJunkResult>> {
        let mut out: Vec<Arc<dyn IJunkResult>> = Vec::new();
        let Some(loc) = target.install_location() else {
            return out;
        };
        if loc.is_empty() {
            return out;
        }
        let full_key =
            r"HKEY_LOCAL_MACHINE\SYSTEM\CurrentControlSet\Services\EventLog\Application";
        let Some(key) = open_read(full_key) else {
            return out;
        };
        let all = self.all_uninstallers.lock().unwrap().clone();
        let others: Vec<ApplicationUninstallerEntry> = all
            .into_iter()
            .filter(|x| x.instance_id != target.instance_id)
            .collect();
        let source = source_of::<EventLogScanner>();
        for name in subkey_names(&key) {
            let m = ConfidenceGenerators::match_string_to_product_name(target, &name);
            if !(0..3).contains(&m) {
                continue;
            }
            let sub_path = combine(full_key, &name);
            let Some(sub) = sub_open(&key, &name) else {
                continue;
            };
            let Some(exe_path) = get_string_safe(&sub, Some("EventMessageFile")) else {
                continue;
            };
            if exe_path.is_empty() {
                continue;
            }
            let exe_dir = directory_name(&exe_path);
            if !path_tools::sub_path_is_inside_base_path(
                Some(loc),
                exe_dir.as_deref(),
                true,
                false,
            ) {
                continue;
            }
            if let Some(node) = make_key_junk(&sub_path, target, source.clone()) {
                node.base
                    .confidence
                    .add_record(ConfidenceRecords::PRODUCT_NAME_PERFECT_MATCH);
                if others.iter().any(|x| {
                    path_tools::sub_path_is_inside_base_path(
                        x.install_location(),
                        exe_dir.as_deref(),
                        true,
                        false,
                    )
                }) {
                    node.base
                        .confidence
                        .add_record(ConfidenceRecords::DIRECTORY_STILL_USED);
                }
                out.push(node as Arc<dyn IJunkResult>);
            }
        }
        out
    }

    fn category_name(&self) -> String {
        localisation::JUNK_EVENT_LOG_GROUP_NAME.to_string()
    }
}

// ---------------------------------------------------------------------------
// FirewallRuleScanner
// ---------------------------------------------------------------------------

/// `FirewallRuleScanner`.
#[derive(Debug, Default)]
pub struct FirewallRuleScanner {
    all_uninstallers: Mutex<Vec<ApplicationUninstallerEntry>>,
}

impl IJunkCreator for FirewallRuleScanner {
    fn setup(&self, all_uninstallers: &[ApplicationUninstallerEntry]) {
        *self.all_uninstallers.lock().unwrap() = all_uninstallers.to_vec();
    }

    fn find_junk(&self, target: &Arc<ApplicationUninstallerEntry>) -> Vec<Arc<dyn IJunkResult>> {
        let mut out: Vec<Arc<dyn IJunkResult>> = Vec::new();
        let Some(loc) = target.install_location() else {
            return out;
        };
        if loc.is_empty() {
            return out;
        }
        const FULL_KEY: &str = r"HKEY_LOCAL_MACHINE\SYSTEM\CurrentControlSet\Services\SharedAccess\Parameters\FirewallPolicy\FirewallRules";
        let Some(key) = open_read(FULL_KEY) else {
            return out;
        };
        let source = source_of::<FirewallRuleScanner>();
        for value_name in value_names(&key) {
            let Some(value) = get_string_safe(&key, Some(&value_name)) else {
                continue;
            };
            if value.is_empty() {
                continue;
            }
            let Some(app_index) = contains_char_ic(&value, "|App=") else {
                continue;
            };
            let start = app_index + 5;
            if start >= value.len() {
                continue;
            }
            let Some(bar_rel) = value[start..].find('|') else {
                continue;
            };
            if bar_rel == 0 {
                continue;
            }
            let full_path = expand_env_vars(&value[start..start + bar_rel]);
            if string_ext::starts_with(&full_path, loc, Comparison::InvariantIgnoreCase) {
                if let Some(node) =
                    make_value_junk(FULL_KEY, &value_name, target, source.clone())
                {
                    node.base
                        .confidence
                        .add_record(ConfidenceRecords::EXPLICIT_CONNECTION);
                    out.push(node as Arc<dyn IJunkResult>);
                }
            }
        }
        out
    }

    fn category_name(&self) -> String {
        localisation::JUNK_FIREWALL_RULE_GROUP_NAME.to_string()
    }
}

// ---------------------------------------------------------------------------
// HeapLeakDetectionScanner
// ---------------------------------------------------------------------------

/// `HeapLeakDetectionScanner`.
#[derive(Debug, Default)]
pub struct HeapLeakDetectionScanner {
    lookup: Mutex<Option<HashMap<String, String>>>,
}

impl IJunkCreator for HeapLeakDetectionScanner {
    fn setup(&self, _all_uninstallers: &[ApplicationUninstallerEntry]) {
        const REG_KEY: &str =
            r"HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\RADAR\HeapLeakDetection\DiagnosedApplications";
        let mut lookup = None;
        if let Some(key) = open_read(REG_KEY) {
            let mut map = HashMap::new();
            for name in subkey_names(&key) {
                map.entry(name.to_lowercase()).or_insert(name);
            }
            lookup = Some(map);
        }
        *self.lookup.lock().unwrap() = lookup;
    }

    fn find_junk(&self, target: &Arc<ApplicationUninstallerEntry>) -> Vec<Arc<dyn IJunkResult>> {
        let guard = self.lookup.lock().unwrap();
        let Some(lookup) = guard.as_ref() else {
            return Vec::new();
        };
        let Some(sorted) = &target.sorted_executables else {
            return Vec::new();
        };
        if sorted.is_empty() {
            return Vec::new();
        }
        const REG_KEY: &str =
            r"HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\RADAR\HeapLeakDetection\DiagnosedApplications";
        let source = source_of::<HeapLeakDetectionScanner>();
        let mut out: Vec<Arc<dyn IJunkResult>> = Vec::new();
        for exe in sorted {
            let lower = file_name(exe).to_lowercase();
            if let Some(hit) = lookup.get(&lower) {
                if let Some(node) =
                    make_key_junk(&combine(REG_KEY, hit), target, source.clone())
                {
                    node.base
                        .confidence
                        .add_record(ConfidenceRecords::EXPLICIT_CONNECTION);
                    out.push(node as Arc<dyn IJunkResult>);
                }
            }
        }
        out
    }

    fn category_name(&self) -> String {
        "HeapLeakDetection".to_string()
    }
}

// ---------------------------------------------------------------------------
// InstallerFoldersScanner
// ---------------------------------------------------------------------------

/// `InstallerFoldersScanner`.
#[derive(Debug, Default)]
pub struct InstallerFoldersScanner {
    all_uninstallers: Mutex<Vec<ApplicationUninstallerEntry>>,
}

impl IJunkCreator for InstallerFoldersScanner {
    fn setup(&self, all_uninstallers: &[ApplicationUninstallerEntry]) {
        *self.all_uninstallers.lock().unwrap() = all_uninstallers.to_vec();
    }

    fn find_junk(&self, target: &Arc<ApplicationUninstallerEntry>) -> Vec<Arc<dyn IJunkResult>> {
        let mut out: Vec<Arc<dyn IJunkResult>> = Vec::new();
        let Some(install_location) = target.install_location() else {
            return out;
        };
        if install_location.is_empty() {
            return out;
        }
        const FULL_KEY: &str =
            r"HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Windows\CurrentVersion\Installer\Folders";
        let Some(key) = open_read(FULL_KEY) else {
            return out;
        };
        let all = self.all_uninstallers.lock().unwrap().clone();
        let other_locations = get_other_install_locations(&all, target);
        let source = source_of::<InstallerFoldersScanner>();
        for value_name in value_names(&key) {
            if !path_tools::sub_path_is_inside_base_path(
                Some(install_location),
                Some(&value_name),
                true,
                true,
            ) {
                continue;
            }
            if let Some(node) = make_value_junk(FULL_KEY, &value_name, target, source.clone()) {
                node.base
                    .confidence
                    .add_record(ConfidenceRecords::EXPLICIT_CONNECTION);
                if other_locations.iter().any(|x| {
                    path_tools::sub_path_is_inside_base_path(
                        Some(x),
                        Some(&value_name),
                        true,
                        true,
                    )
                }) {
                    node.base
                        .confidence
                        .add_record(ConfidenceRecords::DIRECTORY_STILL_USED);
                }
                out.push(node as Arc<dyn IJunkResult>);
            }
        }
        out
    }

    fn category_name(&self) -> String {
        localisation::JUNK_INSTALLED_FOLDERS_GROUP_NAME.to_string()
    }
}

// ---------------------------------------------------------------------------
// RegisteredApplicationsFinder
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct RegAppEntry {
    value_name: String,
    root_key_name: String,
    target_sub_key_path: String,
    app_name: Option<String>,
    app_key: Option<String>,
}

impl RegAppEntry {
    fn new(value_name: String, root_key_name: String, target_sub_key_path: String) -> Self {
        let mut app_name = None;
        let mut app_key = None;
        if value_name.len() == 36 && value_name.starts_with("App") {
            let parts: Vec<&str> = target_sub_key_path
                .split('\\')
                .filter(|s| !s.is_empty())
                .collect();
            if parts.len() >= 2 {
                let mut i = parts.len() as i64 - 2;
                while i >= 8 {
                    if parts[i as usize] == "Packages" {
                        app_name = Some(parts[i as usize + 1].to_string());
                        app_key = Some(parts[..(i as usize + 2)].join("\\"));
                        break;
                    }
                    i -= 1;
                }
            }
        }
        Self {
            value_name,
            root_key_name,
            target_sub_key_path,
            app_name,
            app_key,
        }
    }

    fn target_full_path(&self) -> String {
        combine(&self.root_key_name, &self.target_sub_key_path)
    }

    fn reg_app_full_path(&self) -> String {
        combine(&self.root_key_name, r"Software\RegisteredApplications")
    }
}

/// `RegisteredApplicationsFinder`.
#[derive(Debug, Default)]
pub struct RegisteredApplicationsFinder {
    all_uninstallers: Mutex<Vec<ApplicationUninstallerEntry>>,
    cache: Mutex<Vec<RegAppEntry>>,
}

impl IJunkCreator for RegisteredApplicationsFinder {
    fn setup(&self, all_uninstallers: &[ApplicationUninstallerEntry]) {
        *self.all_uninstallers.lock().unwrap() = all_uninstallers.to_vec();
        const ROOTS: [&str; 2] = [r"HKEY_CURRENT_USER\", r"HKEY_LOCAL_MACHINE\"];
        let mut cache = Vec::new();
        for root in ROOTS {
            let reg_apps_path = combine(root, r"Software\RegisteredApplications");
            let Some(reg_apps) = open_read(&reg_apps_path) else {
                continue;
            };
            for name in value_names(&reg_apps) {
                if let Some(value) = get_string_safe(&reg_apps, Some(&name)) {
                    if !value.is_empty() {
                        let trimmed = value
                            .trim_matches(|c| matches!(c, '\\' | ' ' | '"' | '\''));
                        cache.push(RegAppEntry::new(
                            name,
                            root.to_string(),
                            trimmed.to_string(),
                        ));
                    }
                }
            }
        }
        *self.cache.lock().unwrap() = cache;
    }

    fn find_junk(&self, target: &Arc<ApplicationUninstallerEntry>) -> Vec<Arc<dyn IJunkResult>> {
        let cache = self.cache.lock().unwrap().clone();
        let source = source_of::<RegisteredApplicationsFinder>();
        let mut out: Vec<Arc<dyn IJunkResult>> = Vec::new();
        let is_store_app = target.uninstaller_kind == UninstallerType::StoreApp;

        if is_store_app {
            // C# throws ArgumentException when RatingId is missing; fail closed.
            let Some(rating_id) = target.rating_id() else {
                return out;
            };
            for entry in &cache {
                let Some(app_name) = &entry.app_name else {
                    continue;
                };
                if app_name.eq_ignore_ascii_case(&rating_id) {
                    if let Some(reg_app_result) = make_value_junk(
                        &entry.reg_app_full_path(),
                        &entry.value_name,
                        target,
                        source.clone(),
                    ) {
                        reg_app_result
                            .base
                            .confidence
                            .add_record(ConfidenceRecords::EXPLICIT_CONNECTION);
                        out.push(reg_app_result as Arc<dyn IJunkResult>);
                    }
                    if let Some(app_key) = &entry.app_key {
                        if let Some(app_entry_key) =
                            make_key_junk(app_key, target, source.clone())
                        {
                            app_entry_key
                                .base
                                .confidence
                                .add_record(ConfidenceRecords::EXPLICIT_CONNECTION);
                            app_entry_key
                                .base
                                .confidence
                                .add_record(ConfidenceRecords::IS_STORE_APP);
                            out.push(app_entry_key as Arc<dyn IJunkResult>);
                        }
                    }
                }
            }
        } else {
            for entry in &cache {
                if entry.app_name.is_some() {
                    continue;
                }
                let generated =
                    ConfidenceGenerators::generate_confidence(&entry.value_name, target);
                if generated.is_empty() {
                    continue;
                }
                if let Some(reg_app_result) = make_value_junk(
                    &entry.reg_app_full_path(),
                    &entry.value_name,
                    target,
                    source.clone(),
                ) {
                    reg_app_result
                        .base
                        .confidence
                        .add_range(&generated);
                    out.push(reg_app_result as Arc<dyn IJunkResult>);
                }
                const CAPABILITIES: &str = "\\Capabilities";
                if entry.target_sub_key_path.ends_with(CAPABILITIES) {
                    let target_full = entry.target_full_path();
                    if let Some(cap_result) =
                        make_key_junk(&target_full, target, source.clone())
                    {
                        cap_result.base.confidence.add_range(&generated);
                        out.push(cap_result as Arc<dyn IJunkResult>);
                    }
                    let owner_key =
                        &target_full[..target_full.len() - CAPABILITIES.len()];
                    let sub_conf = ConfidenceGenerators::generate_confidence(
                        &file_name(owner_key),
                        target,
                    );
                    if !sub_conf.is_empty() {
                        if let Some(sub_result) =
                            make_key_junk(owner_key, target, source.clone())
                        {
                            sub_result.base.confidence.add_range(&sub_conf);
                            out.push(sub_result as Arc<dyn IJunkResult>);
                        }
                    }
                }
            }
        }
        out
    }

    fn category_name(&self) -> String {
        "Registered app capabilities".to_string()
    }
}

// ---------------------------------------------------------------------------
// SoftwareRegKeyScanner
// ---------------------------------------------------------------------------

/// `SoftwareRegKeyScanner`.
#[derive(Debug, Default)]
pub struct SoftwareRegKeyScanner {
    all_uninstallers: Mutex<Vec<ApplicationUninstallerEntry>>,
    uninstaller: Mutex<Option<Arc<ApplicationUninstallerEntry>>>,
}

const SOFTWARE_BLACKLIST: [&str; 6] = [
    "Microsoft",
    "Wow6432Node",
    "Windows",
    "Classes",
    "Clients",
    "RegisteredApplications",
];
const INSTALL_DIR_KEY_NAMES: [&str; 9] = [
    "InstallDir",
    "Install_Dir",
    "Install Directory",
    "InstDir",
    "ApplicationPath",
    "Install folder",
    "Last Stable Install Path",
    "TARGETDIR",
    "JavaHome",
];
const EXE_PATH_KEY_NAMES: [&str; 5] = [
    "exe64",
    "exe32",
    "Executable",
    "PathToExe",
    "ExePath",
];
const EXE_OR_DIR_PATH_KEY_NAMES: [&str; 5] = [
    "Path",
    "Path64",
    "pth",
    "PlayerPath",
    "AppPath",
];

fn software_reg_keys() -> Vec<&'static str> {
    if process_tools::is_64_bit_process() {
        vec![
            KEY_LM,
            KEY_CU,
            KEY_VIRTUAL_STORE_CU,
            KEY_VIRTUAL_STORE_LM,
            KEY_LM_WOW,
            KEY_CU_WOW,
            KEY_VIRTUAL_STORE_CU_WOW,
            KEY_VIRTUAL_STORE_LM_WOW,
        ]
    } else {
        vec![
            KEY_LM,
            KEY_CU,
            KEY_VIRTUAL_STORE_CU,
            KEY_VIRTUAL_STORE_LM,
        ]
    }
}

impl SoftwareRegKeyScanner {
    fn test_value_for_matches(
        &self,
        software_key: &RegKey,
        value_name: &str,
        install_location: Option<&str>,
    ) -> bool {
        let is_any = |list: &[&str], name: &str| {
            list.iter().any(|x| x.eq_ignore_ascii_case(name))
        };
        if is_any(&INSTALL_DIR_KEY_NAMES, value_name) {
            let value = get_string_safe(software_key, Some(value_name));
            path_tools::sub_path_is_inside_base_path(
                install_location,
                value.as_deref(),
                true,
                true,
            )
        } else if is_any(&EXE_PATH_KEY_NAMES, value_name) {
            let value = get_string_safe(software_key, Some(value_name));
            self.test_paths_match_exe(value.as_deref(), install_location)
        } else if is_any(&EXE_OR_DIR_PATH_KEY_NAMES, value_name) {
            let value = get_string_safe(software_key, Some(value_name));
            let path_exists = value
                .as_deref()
                .map(|v| !v.is_empty() && Path::new(v).is_file())
                .unwrap_or(false);
            if path_exists {
                self.test_paths_match_exe(value.as_deref(), install_location)
            } else {
                path_tools::sub_path_is_inside_base_path(
                    install_location,
                    value.as_deref(),
                    true,
                    true,
                )
            }
        } else {
            let value = get_string_safe(software_key, None);
            path_tools::sub_path_is_inside_base_path(
                install_location,
                value.as_deref(),
                true,
                true,
            )
        }
    }

    fn test_paths_match_exe(&self, key_value: Option<&str>, install_location: Option<&str>) -> bool {
        let Some(key_value) = key_value else {
            return false;
        };
        if key_value.is_empty() {
            return false;
        }
        let parent = directory_name(key_value);
        path_tools::sub_path_is_inside_base_path(
            install_location,
            parent.as_deref(),
            true,
            true,
        )
    }

    fn find_junk_recursively(
        &self,
        software_key: &RegKey,
        software_key_path: &str,
        level: i32,
        target: &Arc<ApplicationUninstallerEntry>,
        all_arcs: &[Arc<ApplicationUninstallerEntry>],
        source: &Arc<dyn IJunkCreator>,
    ) -> Vec<Arc<RegistryKeyJunk>> {
        let mut added: Vec<Arc<RegistryKeyJunk>> = Vec::new();
        let mut children: Vec<Arc<RegistryKeyJunk>> = Vec::new();
        let install_location = target.install_location();

        // C# catches Argument/Security/ObjectDisposed at this level; in Rust
        // errors are handled per registry operation.
        if level > -1 {
            let key_name = file_name(software_key_path);
            let key_dir = directory_name(software_key_path).unwrap_or_default();
            let mut confidence = ConfidenceGenerators::generate_confidence_level(
                &key_name,
                &key_dir,
                level,
                target,
            );
            let values = value_names(software_key);
            if values
                .iter()
                .any(|v| self.test_value_for_matches(software_key, v, install_location))
            {
                confidence.push(ConfidenceRecords::EXPLICIT_CONNECTION);
            }
            if !confidence.is_empty() {
                if let Some(new_node) =
                    make_key_junk(software_key_path, target, source.clone())
                {
                    new_node.base.confidence.add_range(&confidence);
                    added.push(new_node);
                }
            }
        }

        if level <= 1 {
            for sub_name in subkey_names(software_key) {
                if SOFTWARE_BLACKLIST
                    .iter()
                    .any(|x| x.eq_ignore_ascii_case(&sub_name))
                {
                    continue;
                }
                if let Some(sub_key) = sub_open(software_key, &sub_name) {
                    let sub_path = combine(software_key_path, &sub_name);
                    let found = self.find_junk_recursively(
                        &sub_key,
                        &sub_path,
                        level + 1,
                        target,
                        all_arcs,
                        source,
                    );
                    children.extend(found);
                }
            }
        }

        let keyed: Vec<(Arc<dyn IJunkResult>, String)> = added
            .iter()
            .map(|x| {
                (
                    x.clone() as Arc<dyn IJunkResult>,
                    x.reg_key_name(),
                )
            })
            .collect();
        ConfidenceGenerators::test_for_similar_names(target, all_arcs, &keyed);

        let mut return_list = added;
        return_list.extend(children);
        return_list
    }

    fn scan_related_keys(
        &self,
        input: &[Arc<RegistryKeyJunk>],
        target: &Arc<ApplicationUninstallerEntry>,
        source: &Arc<dyn IJunkCreator>,
    ) -> Vec<Arc<RegistryKeyJunk>> {
        let mut output: Vec<Arc<RegistryKeyJunk>> = Vec::new();
        let roots_order = [KEY_LM_WOW, KEY_CU_WOW, KEY_LM, KEY_CU];
        let keys = software_reg_keys();

        for node in input {
            let node_full = node.full_reg_key_path.clone();
            let Some(matched_root) = roots_order.iter().find(|key| {
                string_ext::starts_with(&node_full, key, Comparison::InvariantIgnoreCase)
            }) else {
                continue;
            };
            if node_full.len() <= matched_root.len() {
                continue;
            }
            let node_name = &node_full[matched_root.len() + 1..];

            for key_to_test in &keys {
                if key_to_test.eq_ignore_ascii_case(matched_root) {
                    continue;
                }
                let node_path = combine(key_to_test, node_name);
                if let Some(existing) = input
                    .iter()
                    .find(|x| path_tools::paths_equal(&x.full_reg_key_path, &node_path))
                {
                    let existing_parts = existing.base.confidence.confidence_parts();
                    let add: Vec<ConfidenceRecord> = node
                        .base
                        .confidence
                        .confidence_parts()
                        .into_iter()
                        .filter(|rec| !existing_parts.iter().any(|x| x == rec))
                        .collect();
                    if !add.is_empty() {
                        existing.base.confidence.add_range(&add);
                    }
                } else if open_read(&node_path).is_some() {
                    if let Some(new_node) = make_key_junk(&node_path, target, source.clone()) {
                        new_node
                            .base
                            .confidence
                            .add_range(&node.base.confidence.confidence_parts());
                        output.push(new_node);
                    }
                }
            }
        }
        output
    }
}

impl IJunkCreator for SoftwareRegKeyScanner {
    fn setup(&self, all_uninstallers: &[ApplicationUninstallerEntry]) {
        *self.all_uninstallers.lock().unwrap() = all_uninstallers.to_vec();
    }

    fn find_junk(&self, target: &Arc<ApplicationUninstallerEntry>) -> Vec<Arc<dyn IJunkResult>> {
        *self.uninstaller.lock().unwrap() = Some(target.clone());
        let all = self.all_uninstallers.lock().unwrap().clone();
        let all_arcs = all_to_arcs(&all);
        let source: Arc<dyn IJunkCreator> = Arc::new(SoftwareRegKeyScanner::default());
        let mut output: Vec<Arc<RegistryKeyJunk>> = Vec::new();

        for software_key_name in software_reg_keys() {
            if let Some(software_key) = open_read(software_key_name) {
                let found = self.find_junk_recursively(
                    &software_key,
                    software_key_name,
                    -1,
                    target,
                    &all_arcs,
                    &source,
                );
                output.extend(found);
            }
        }

        let related = self.scan_related_keys(&output, target, &source);
        output.extend(related);
        output
            .into_iter()
            .map(|x| x as Arc<dyn IJunkResult>)
            .collect()
    }

    fn category_name(&self) -> String {
        localisation::JUNK_REGISTRY_GROUP_NAME.to_string()
    }
}

// ---------------------------------------------------------------------------
// TracingScanner
// ---------------------------------------------------------------------------

/// `TracingScanner`.
#[derive(Debug, Default)]
pub struct TracingScanner {
    all_entries: Mutex<Vec<ApplicationUninstallerEntry>>,
}

impl IJunkCreator for TracingScanner {
    fn setup(&self, all_uninstallers: &[ApplicationUninstallerEntry]) {
        *self.all_entries.lock().unwrap() = all_uninstallers.to_vec();
    }

    fn find_junk(&self, target: &Arc<ApplicationUninstallerEntry>) -> Vec<Arc<dyn IJunkResult>> {
        const TRACING_KEY: &str = r"SOFTWARE\Microsoft\Tracing";
        const FULL_TRACING_KEY: &str = r"HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Tracing";
        let _ = TRACING_KEY;
        let source = source_of::<TracingScanner>();
        let mut results: Vec<Arc<RegistryKeyJunk>> = Vec::new();

        if let Some(key) = open_read(FULL_TRACING_KEY) {
            for sub_key_name in subkey_names(&key) {
                let Some(i) = sub_key_name.rfind('_') else {
                    continue;
                };
                if i == 0 {
                    continue;
                }
                let str_ = &sub_key_name[..i];
                let full_sub = combine(FULL_TRACING_KEY, &sub_key_name);
                let conf = ConfidenceGenerators::generate_confidence_level(
                    str_, &full_sub, 0, target,
                );
                if !conf.is_empty() {
                    if let Some(node) = make_key_junk(&full_sub, target, source.clone()) {
                        node.base.confidence.add_range(&conf);
                        results.push(node);
                    }
                }
            }
        }

        let all = self.all_entries.lock().unwrap().clone();
        let all_arcs = all_to_arcs(&all);
        let keyed: Vec<(Arc<dyn IJunkResult>, String)> = results
            .iter()
            .map(|x| (x.clone() as Arc<dyn IJunkResult>, x.reg_key_name()))
            .collect();
        ConfidenceGenerators::test_for_similar_names(target, &all_arcs, &keyed);

        results
            .into_iter()
            .map(|x| x as Arc<dyn IJunkResult>)
            .collect()
    }

    fn category_name(&self) -> String {
        localisation::JUNK_TRACING_GROUP_NAME.to_string()
    }
}

// ---------------------------------------------------------------------------
// UninstallerKeySearcher
// ---------------------------------------------------------------------------

/// `UninstallerKeySearcher`.
#[derive(Debug, Default)]
pub struct UninstallerKeySearcher {
    target_keys: Mutex<Vec<(String, String)>>,
}

fn installer_subkey_paths() -> Vec<String> {
    let mut paths = vec![
        r"SOFTWARE\Classes\Installer\Products".to_string(),
        r"SOFTWARE\Classes\Installer\Features".to_string(),
        r"SOFTWARE\Classes\Installer\Patches".to_string(),
    ];
    if let Some(sid) = windows_tools::get_user_sid_string() {
        if !sid.is_empty() && sid.chars().count() > 9 {
            let user_data = combine(
                r"SOFTWARE\Microsoft\Windows\CurrentVersion\Installer\UserData",
                &sid,
            );
            paths.push(combine(&user_data, "Products"));
            paths.push(combine(&user_data, "Patches"));
            paths.push(combine(&user_data, "Components"));
        }
    }
    paths
}

impl IJunkCreator for UninstallerKeySearcher {
    fn setup(&self, _all_uninstallers: &[ApplicationUninstallerEntry]) {
        let mut keys = Vec::new();
        for sub in installer_subkey_paths() {
            let full = format!(r"HKEY_LOCAL_MACHINE\{sub}");
            let Some(key) = open_read(&full) else {
                continue;
            };
            for name in subkey_names(&key) {
                keys.push((full.clone(), name));
            }
        }
        *self.target_keys.lock().unwrap() = keys;
    }

    fn find_junk(&self, target: &Arc<ApplicationUninstallerEntry>) -> Vec<Arc<dyn IJunkResult>> {
        let source = source_of::<UninstallerKeySearcher>();
        let mut out: Vec<Arc<dyn IJunkResult>> = Vec::new();

        if target.reg_key_still_exists() {
            if let Some(reg_path) = &target.registry_path {
                if !reg_path.is_empty() {
                    if let Some(node) = make_key_junk(reg_path, target, source.clone()) {
                        node.base
                            .confidence
                            .add_record(ConfidenceRecords::IS_UNINSTALLER_REGISTRY_KEY);
                        out.push(node as Arc<dyn IJunkResult>);
                    }
                }
            }
        }

        if target.uninstaller_kind == UninstallerType::Msiexec
            && target.bundle_provider_key != guid_tools::EMPTY
        {
            let upgrade = msi_tools::convert_between_upgrade_and_product_code(
                &target.bundle_provider_key,
            );
            let upgrade_key = msi_tools::guid_to_n_string(&upgrade);
            let keys = self.target_keys.lock().unwrap().clone();
            for (parent, value) in keys {
                if value.eq_ignore_ascii_case(&upgrade_key) {
                    if let Some(node) =
                        make_key_junk(&combine(&parent, &value), target, source.clone())
                    {
                        node.base
                            .confidence
                            .add_record(ConfidenceRecords::EXPLICIT_CONNECTION);
                        out.push(node as Arc<dyn IJunkResult>);
                    }
                }
            }
        }
        out
    }

    fn category_name(&self) -> String {
        localisation::JUNK_UNINSTALLER_KEY_GROUP_NAME.to_string()
    }
}

// ---------------------------------------------------------------------------
// UserAssistScanner
// ---------------------------------------------------------------------------

/// `UserAssistScanner`.
#[derive(Debug, Default)]
pub struct UserAssistScanner;

fn rot13(input: &str) -> String {
    input
        .chars()
        .map(|x| {
            if x.is_ascii_lowercase() {
                (((x as u32 - 'a' as u32 + 13) % 26) + 'a' as u32) as u8 as char
            } else if x.is_ascii_uppercase() {
                (((x as u32 - 'A' as u32 + 13) % 26) + 'A' as u32) as u8 as char
            } else {
                x
            }
        })
        .collect()
}

impl IJunkCreator for UserAssistScanner {
    fn setup(&self, _all_uninstallers: &[ApplicationUninstallerEntry]) {}

    fn find_junk(&self, target: &Arc<ApplicationUninstallerEntry>) -> Vec<Arc<dyn IJunkResult>> {
        let mut out: Vec<Arc<dyn IJunkResult>> = Vec::new();
        let Some(loc) = target.install_location() else {
            return out;
        };
        if loc.is_empty() {
            return out;
        }
        const GUIDS: [&str; 4] = [
            "{75048700-EF1F-11D0-9888-006097DEACF9}",
            "{5E6AB780-7743-11CF-A12B-00AA004AE837",
            "{CEBFF5CD-ACE2-4F4F-9178-9926F41749EA}",
            "{F4E57C4B-2036-45F0-A9AB-443BCFE33D9F}}",
        ];
        let source = source_of::<UserAssistScanner>();
        for guid in GUIDS {
            let full = format!(
                r"{KEY_CU}\Microsoft\Windows\CurrentVersion\Explorer\UserAssist\{guid}\Count"
            );
            let Some(key) = open_read(&full) else {
                continue;
            };
            for value_name in value_names(&key) {
                let mut converted = rot13(&value_name);
                let guid_end = match converted.find('}') {
                    Some(i) => i + 1,
                    None => 0,
                };
                if guid_end > 0 {
                    if let Some(parsed) = guid_tools::guid_try_parse(&converted[..guid_end]) {
                        let folder = known_folders::get_known_folder_path(
                            guid_bytes_to_tuple(&parsed),
                        )
                        .unwrap_or_default();
                        converted = format!("{folder}{}", &converted[guid_end..]);
                    }
                }
                if string_ext::starts_with(&converted, loc, Comparison::InvariantIgnoreCase) {
                    if let Some(node) =
                        make_value_junk(&full, &value_name, target, source.clone())
                    {
                        // RegistryValueJunk's fields are public.
                        if let Ok(mut node) = Arc::try_unwrap(node) {
                            node.display_value_name = Some(converted);
                            node.base
                                .confidence
                                .add_record(ConfidenceRecords::EXPLICIT_CONNECTION);
                            out.push(Arc::new(node) as Arc<dyn IJunkResult>);
                        }
                    }
                }
            }
        }
        out
    }

    fn category_name(&self) -> String {
        localisation::JUNK_USER_ASSIST_GROUP_NAME.to_string()
    }
}

// ---------------------------------------------------------------------------
// ComScanner
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct ComEntry {
    guid: String,
    interface_names: Vec<String>,
    full_filename: Option<String>,
    prog_id: Option<String>,
    version_independent_prog_id: Option<String>,
}

impl ComEntry {
    fn new(guid: &str) -> Self {
        Self {
            guid: guid.to_string(),
            interface_names: Vec::new(),
            full_filename: None,
            prog_id: None,
            version_independent_prog_id: None,
        }
    }
}

const CLASSES_KEYS: [&str; 4] = [
    r"HKEY_LOCAL_MACHINE\SOFTWARE\Classes",
    r"HKEY_LOCAL_MACHINE\SOFTWARE\Classes\WOW6432Node",
    r"HKEY_CURRENT_USER\SOFTWARE\Classes",
    r"HKEY_CURRENT_USER\SOFTWARE\Classes\WOW6432Node",
];

fn is_system_guid(guid: &str) -> bool {
    if guid.is_empty() {
        return true;
    }
    guid.contains("-0000-") || !guid.starts_with('{')
}

/// `ComScanner`.
#[derive(Debug, Default)]
pub struct ComScanner {
    all_uninstallers: Mutex<Vec<ApplicationUninstallerEntry>>,
    com_entries: Mutex<Vec<ComEntry>>,
    extension_key_names: Mutex<HashMap<String, Vec<String>>>,
}

impl ComScanner {
    fn get_clsid_entries(results: &mut Vec<ComEntry>, classes_path: &str) {
        let clsid_path = combine(classes_path, "CLSID");
        let Some(clsid) = open_ignore(&clsid_path) else {
            return;
        };
        for clsid_guid in subkey_names(&clsid) {
            if is_system_guid(&clsid_guid) {
                continue;
            }
            let Some(guid_key) = sub_open(&clsid, &clsid_guid) else {
                continue;
            };
            let existing_idx = results
                .iter()
                .position(|x| x.guid.eq_ignore_ascii_case(&clsid_guid));
            let mut result = match existing_idx {
                Some(i) => results[i].clone(),
                None => ComEntry::new(&clsid_guid),
            };

            let Some(inproc_key) = sub_open(&guid_key, "InprocServer32") else {
                continue;
            };
            let Some(path) = default_string(&inproc_key) else {
                continue;
            };
            if path.is_empty() {
                continue;
            }
            let path = match path_tools::normalize_path(Some(&path)) {
                Ok(p) => p,
                Err(_) => continue,
            };
            if UninstallToolsGlobalConfig::is_system_directory(&path) {
                continue;
            }
            if let Ok(normalized) =
                path_tools::normalize_path(Some(&expand_env_vars(&path)))
            {
                result.full_filename = Some(normalized);
            }

            if let Some(prog_id_key) = sub_open(&guid_key, "ProgID") {
                result.prog_id = default_string(&prog_id_key);
            }
            if let Some(indep_key) = sub_open(&guid_key, "VersionIndependentProgID") {
                result.version_independent_prog_id = default_string(&indep_key);
            }

            match existing_idx {
                Some(i) => results[i] = result.clone(),
                None => {}
            }
            results.push(result);
        }
    }

    fn get_type_lib_entries(results: &mut Vec<ComEntry>, classes_path: &str) {
        let type_lib_path = combine(classes_path, "TypeLib");
        let Some(type_lib) = open_ignore(&type_lib_path) else {
            return;
        };
        for type_lib_guid in subkey_names(&type_lib) {
            if is_system_guid(&type_lib_guid) {
                continue;
            }
            let Some(guid_key) = sub_open(&type_lib, &type_lib_guid) else {
                continue;
            };
            let Some(version_key_name) = subkey_names(&guid_key).into_iter().next() else {
                continue;
            };
            let existing_idx = results
                .iter()
                .position(|x| x.guid.eq_ignore_ascii_case(&type_lib_guid));
            let mut result = match existing_idx {
                Some(i) => results[i].clone(),
                None => ComEntry::new(&type_lib_guid),
            };

            let file_key_paths = [
                combine(&version_key_name, r"0\win32"),
                combine(&version_key_name, r"0\win64"),
            ];
            for file_key_path in file_key_paths {
                let Some(file_key) = sub_open(&guid_key, &file_key_path) else {
                    continue;
                };
                let Some(path) = default_string(&file_key) else {
                    continue;
                };
                if path.is_empty() {
                    continue;
                }
                let Ok(path) = path_tools::normalize_path(Some(&path)) else {
                    continue;
                };
                if UninstallToolsGlobalConfig::is_system_directory(&path) {
                    continue;
                }
                if let Ok(normalized) =
                    path_tools::normalize_path(Some(&expand_env_vars(&path)))
                {
                    result.full_filename = Some(normalized);
                }
                match existing_idx {
                    Some(i) => results[i] = result.clone(),
                    None => {}
                }
                results.push(result.clone());
                break;
            }
        }
    }

    fn junk_from_key(
        &self,
        target: &Arc<ApplicationUninstallerEntry>,
        key_path: &str,
        source: &Arc<dyn IJunkCreator>,
    ) -> Option<Arc<dyn IJunkResult>> {
        let node = make_key_junk(key_path, target, source.clone())?;
        node.base
            .confidence
            .add_record(ConfidenceRecords::EXPLICIT_CONNECTION);
        Some(node as Arc<dyn IJunkResult>)
    }

    fn junk_from_value(
        &self,
        target: &Arc<ApplicationUninstallerEntry>,
        key_path: &str,
        value_name: &str,
        source: &Arc<dyn IJunkCreator>,
    ) -> Option<Arc<dyn IJunkResult>> {
        let node = make_value_junk(key_path, value_name, target, source.clone())?;
        node.base
            .confidence
            .add_record(ConfidenceRecords::EXPLICIT_CONNECTION);
        Some(node as Arc<dyn IJunkResult>)
    }
}

impl IJunkCreator for ComScanner {
    fn setup(&self, all_uninstallers: &[ApplicationUninstallerEntry]) {
        *self.all_uninstallers.lock().unwrap() = all_uninstallers.to_vec();
        let mut com_entries: Vec<ComEntry> = Vec::new();
        let mut ext_map: HashMap<String, Vec<String>> = HashMap::new();

        for classes_key_path in CLASSES_KEYS {
            let Some(classes_key) = open_ignore(classes_key_path) else {
                continue;
            };
            let exts: Vec<String> = subkey_names(&classes_key)
                .into_iter()
                .filter(|x| x.starts_with('.'))
                .collect();
            ext_map.insert(classes_key_path.to_string(), exts);

            Self::get_clsid_entries(&mut com_entries, classes_key_path);
            Self::get_type_lib_entries(&mut com_entries, classes_key_path);
        }

        for classes_key_path in CLASSES_KEYS {
            let interfaces_path = combine(classes_key_path, "Interface");
            let Some(interfaces_key) = open_ignore(&interfaces_path) else {
                continue;
            };
            for single_interface_key in subkey_names(&interfaces_key) {
                let proxy_rel = combine(&single_interface_key, "ProxyStubClsid32");
                let Some(proxy_key) = sub_open(&interfaces_key, &proxy_rel) else {
                    continue;
                };
                let Some(proxy_guid) = default_string(&proxy_key) else {
                    continue;
                };
                if let Some(match_class) = com_entries
                    .iter_mut()
                    .find(|x| x.guid.eq_ignore_ascii_case(&proxy_guid))
                {
                    match_class
                        .interface_names
                        .push(combine(&interfaces_path, &single_interface_key));
                }
            }
        }

        *self.com_entries.lock().unwrap() = com_entries;
        *self.extension_key_names.lock().unwrap() = ext_map;
    }

    fn find_junk(&self, target: &Arc<ApplicationUninstallerEntry>) -> Vec<Arc<dyn IJunkResult>> {
        let mut out: Vec<Arc<dyn IJunkResult>> = Vec::new();
        let Some(loc) = target.install_location() else {
            return out;
        };
        if loc.is_empty() {
            return out;
        }
        if UninstallToolsGlobalConfig::is_system_directory(loc) {
            return out;
        }
        let entries = self.com_entries.lock().unwrap().clone();
        let ext_map = self.extension_key_names.lock().unwrap().clone();
        let source: Arc<dyn IJunkCreator> = Arc::new(ComScanner::default());

        for com_entry in &entries {
            if !path_tools::sub_path_is_inside_base_path(
                Some(loc),
                com_entry.full_filename.as_deref(),
                true,
                true,
            ) {
                continue;
            }

            for interface_path in &com_entry.interface_names {
                if open_ignore(interface_path).is_some() {
                    if let Some(j) = self.junk_from_key(target, interface_path, &source) {
                        out.push(j);
                    }
                }
            }

            for classes_key_path in CLASSES_KEYS {
                let classes_key = combine(classes_key_path, "");
                let _ = &classes_key;
                // Verify the classes root is accessible (matches C# continue).
                if open_ignore(classes_key_path).is_none() {
                    continue;
                }

                let mut target_sub_paths: Vec<String> = vec![
                    combine("CLSID", &com_entry.guid),
                    combine("TypeLib", &com_entry.guid),
                ];
                if let Some(p) = &com_entry.prog_id {
                    target_sub_paths.push(p.clone());
                }
                if let Some(p) = &com_entry.version_independent_prog_id {
                    target_sub_paths.push(p.clone());
                }
                for sub in target_sub_paths {
                    let full = combine(classes_key_path, &sub);
                    if open_read(&full).is_some() {
                        if let Some(j) = self.junk_from_key(target, &full, &source) {
                            out.push(j);
                        }
                    }
                }

                let Some(ext_names) = ext_map.get(classes_key_path) else {
                    continue;
                };
                for ext_name in ext_names {
                    let ext_path = combine(classes_key_path, ext_name);
                    let Some(extension_key) = open_read(&ext_path) else {
                        continue;
                    };

                    let shell_ex_path = combine(&ext_path, "ShellEx");
                    if let Some(shell_ex_key) = sub_open(&extension_key, "ShellEx") {
                        for shell_sub_name in subkey_names(&shell_ex_key) {
                            let shell_sub_path = combine(&shell_ex_path, &shell_sub_name);
                            let Some(shell_sub_key) =
                                sub_open(&shell_ex_key, &shell_sub_name)
                            else {
                                continue;
                            };
                            if let Some(val) = default_string(&shell_sub_key) {
                                if val.eq_ignore_ascii_case(&com_entry.guid) {
                                    if let Some(j) =
                                        self.junk_from_key(target, &shell_sub_path, &source)
                                    {
                                        out.push(j);
                                    }
                                }
                            }
                        }
                    }

                    if let Some(persistent_handler_key) =
                        sub_open(&extension_key, "PersistentHandler")
                    {
                        if let Some(val) = default_string(&persistent_handler_key) {
                            if val.eq_ignore_ascii_case(&com_entry.guid) {
                                let path = combine(&ext_path, "PersistentHandler");
                                if let Some(j) = self.junk_from_key(target, &path, &source) {
                                    out.push(j);
                                }
                            }
                        }
                    }

                    if com_entry.prog_id.is_some()
                        || com_entry.version_independent_prog_id.is_some()
                    {
                        if let Some(open_with_key) =
                            sub_open(&extension_key, "OpenWithProgIDs")
                        {
                            let open_with_path = combine(&ext_path, "OpenWithProgIDs");
                            for prog_id_name in value_names(&open_with_key) {
                                let matches_prog = com_entry
                                    .prog_id
                                    .as_ref()
                                    .map(|p| p.eq_ignore_ascii_case(&prog_id_name))
                                    .unwrap_or(false);
                                let matches_vi = com_entry
                                    .version_independent_prog_id
                                    .as_ref()
                                    .map(|p| p.eq_ignore_ascii_case(&prog_id_name))
                                    .unwrap_or(false);
                                if matches_prog || matches_vi {
                                    if let Some(j) = self.junk_from_value(
                                        target,
                                        &open_with_path,
                                        &prog_id_name,
                                        &source,
                                    ) {
                                        out.push(j);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        out
    }

    fn category_name(&self) -> String {
        localisation::JUNK_CLSID_GROUP_NAME.to_string()
    }
}

#[allow(dead_code)]
fn _unused_registry_helpers(_: Option<String>) -> Option<String> {
    get_string_safe_from_str(None)
}

#[allow(dead_code)]
fn _unused_csidl() -> Csidl {
    Csidl::Windows
}
