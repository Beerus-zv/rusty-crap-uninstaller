//! Port of `UninstallTools/Lists/*`: comparison targets, filter conditions,
//! filters and the uninstall list file format.

use std::path::Path;

use regex::Regex;

use crate::entry::ApplicationUninstallerEntry;
use crate::uninstaller_type::UninstallerType;
use crate::xml;

// --- ComparisonMethod -----------------------------------------------------

/// C# `ComparisonMethod`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ComparisonMethod {
    Equals,
    #[default]
    Any,
    Contains,
    StartsWith,
    EndsWith,
    Regex,
}

impl ComparisonMethod {
    pub fn as_str(self) -> &'static str {
        match self {
            ComparisonMethod::Equals => "Equals",
            ComparisonMethod::Any => "Any",
            ComparisonMethod::Contains => "Contains",
            ComparisonMethod::StartsWith => "StartsWith",
            ComparisonMethod::EndsWith => "EndsWith",
            ComparisonMethod::Regex => "Regex",
        }
    }

    /// Neutral-resource display name (`Localisation.resx`).
    pub fn display_name(self) -> &'static str {
        match self {
            ComparisonMethod::Equals => "Equals",
            ComparisonMethod::Any => "Contains any",
            ComparisonMethod::Contains => "Contains",
            ComparisonMethod::StartsWith => "Starts with",
            ComparisonMethod::EndsWith => "Ends with",
            ComparisonMethod::Regex => "Regex",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "Equals" => ComparisonMethod::Equals,
            "Any" => ComparisonMethod::Any,
            "Contains" => ComparisonMethod::Contains,
            "StartsWith" => ComparisonMethod::StartsWith,
            "EndsWith" => ComparisonMethod::EndsWith,
            "Regex" => ComparisonMethod::Regex,
            _ => return None,
        })
    }
}

impl std::fmt::Display for ComparisonMethod {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

// --- ComparisonTargetInfo -------------------------------------------------

const BOOL_STRINGS: &[&str] = &["True", "False"];
const MACHINE_STRINGS: &[&str] = &["ARM64", "Ia64", "Unknown", "X64", "X86"];
const UNINSTALLER_STRINGS: &[&str] = &[
    "Chocolatey",
    "InnoSetup",
    "InstallShield",
    "Msiexec",
    "Nsis",
    "Oculus",
    "PowerShell",
    "SdbInst",
    "SimpleDelete",
    "Steam",
    "StoreApp",
    "Unknown",
    "WindowsFeature",
    "WindowsUpdate",
];

/// C# `ComparisonTargetInfo` entry. `all` marks `AllTargetComparison`, which
/// has no id and no getter.
#[derive(Debug, Clone)]
pub struct ComparisonTargetInfo {
    pub id: Option<&'static str>,
    pub display_name: &'static str,
    pub possible_strings: Option<&'static [&'static str]>,
    getter: Option<fn(&ApplicationUninstallerEntry) -> Option<String>>,
    pub is_all: bool,
}

impl ComparisonTargetInfo {
    /// Gets the string value of this target for an entry (`Getter`).
    pub fn getter(&self, entry: &ApplicationUninstallerEntry) -> Option<String> {
        self.getter.and_then(|f| f(entry))
    }
}

fn bool_str(v: bool) -> Option<String> {
    Some(if v { "True" } else { "False" }.to_string())
}

#[allow(dead_code)]
fn enum_sorted<T: Copy>(values: &[T], as_str: fn(T) -> &'static str) -> String {
    let mut names: Vec<&'static str> = values.iter().map(|v| as_str(*v)).collect();
    names.sort_unstable();
    names.join(",")
}

/// The declared target table in C# metadata order (matches the order
/// `typeof(ApplicationUninstallerEntry).GetProperties()` yields).
static COMPARISON_TARGETS: &[ComparisonTargetInfo] = &[];

/// Because `ComparisonTargetInfo` holds fn pointers it is built once and kept
/// in a `OnceLock`; ordering and ids mirror the C# reflection list exactly.
pub fn comparison_targets() -> &'static [ComparisonTargetInfo] {
    use std::sync::OnceLock;
    static TARGETS: OnceLock<Vec<ComparisonTargetInfo>> = OnceLock::new();
    TARGETS.get_or_init(|| {
        let _ = COMPARISON_TARGETS;
        build_targets()
    })
}

/// `ComparisonTargetInfo.AllTargetComparison`.
pub fn all_target_comparison() -> &'static ComparisonTargetInfo {
    use std::sync::OnceLock;
    static ALL: OnceLock<ComparisonTargetInfo> = OnceLock::new();
    ALL.get_or_init(|| ComparisonTargetInfo {
        id: None,
        display_name: "All properties",
        possible_strings: None,
        getter: None,
        is_all: true,
    })
}

fn build_targets() -> Vec<ComparisonTargetInfo> {
    fn t(
        id: &'static str,
        display_name: &'static str,
        getter: fn(&ApplicationUninstallerEntry) -> Option<String>,
        possible_strings: Option<&'static [&'static str]>,
    ) -> ComparisonTargetInfo {
        ComparisonTargetInfo {
            id: Some(id),
            display_name,
            possible_strings,
            getter: Some(getter),
            is_all: false,
        }
    }

    vec![
        t("DisplayName", "Display name", |e| Some(e.display_name()), None),
        t("AboutUrl", "Webpage", |e| e.about_url.clone(), None),
        t("BundleProviderKey", "Product code", |e| {
            Some(kloc_tools::tools::guid_tools::format_guid(
                &e.bundle_provider_key,
            ))
        }, None),
        t("DisplayVersion", "Version", |e| e.display_version.clone(), None),
        t("InstallLocation", "Installation location", |e| {
            e.install_location().map(str::to_string)
        }, None),
        t("InstallSource", "Installation source", |e| {
            e.install_source().map(str::to_string)
        }, None),
        t("Is64Bit", "Is a 64bit application", |e| {
            Some(e.is64_bit.localised_name().to_string())
        }, Some(MACHINE_STRINGS)),
        t("IsProtected", "Is protected", |e| bool_str(e.is_protected), Some(BOOL_STRINGS)),
        t("IsOrphaned", "Is unregistered", |e| bool_str(e.is_orphaned), Some(BOOL_STRINGS)),
        t("IsUpdate", "Is an update", |e| bool_str(e.is_update), Some(BOOL_STRINGS)),
        t("IsScriptTweak", "IsScriptTweak", |e| {
            bool_str(e.is_script_tweak())
        }, Some(BOOL_STRINGS)),
        t("IsValid", "Is valid", |e| bool_str(e.is_valid), Some(BOOL_STRINGS)),
        t("IsWebBrowser", "Is a web browser", |e| bool_str(e.is_web_browser), Some(BOOL_STRINGS)),
        t("ModifyPath", "Modify path", |e| e.modify_path().map(str::to_string), None),
        t("Publisher", "Publisher name", |e| e.publisher.clone(), None),
        t("QuietUninstallString", "Quiet uninstall string", |e| {
            e.quiet_uninstall_string.clone()
        }, None),
        t("RegistryKeyName", "Registry key name", |e| e.registry_key_name.clone(), None),
        t("HasStartups", "Can start automatically", |e| {
            bool_str(e.has_startups())
        }, Some(BOOL_STRINGS)),
        t("SystemComponent", "Is a system component", |e| {
            bool_str(e.system_component)
        }, Some(BOOL_STRINGS)),
        t("UninstallerFullFilename", "Uninstaller file name", |e| {
            e.uninstaller_full_filename().map(str::to_string)
        }, None),
        t("UninstallerKind", "Uninstaller type", |e| {
            Some(e.uninstaller_kind.as_str().to_string())
        }, Some(UNINSTALLER_STRINGS)),
        t("UninstallString", "Uninstall string", |e| {
            e.uninstall_string_opt().map(str::to_string)
        }, None),
    ]
}

/// Used by the `UninstallerKind` enum-name ordering check.
pub fn uninstaller_type_names_sorted() -> Vec<&'static str> {
    let mut v: Vec<&'static str> = [
        UninstallerType::Unknown,
        UninstallerType::Msiexec,
        UninstallerType::InnoSetup,
        UninstallerType::Steam,
        UninstallerType::Nsis,
        UninstallerType::InstallShield,
        UninstallerType::SdbInst,
        UninstallerType::WindowsFeature,
        UninstallerType::WindowsUpdate,
        UninstallerType::StoreApp,
        UninstallerType::SimpleDelete,
        UninstallerType::Chocolatey,
        UninstallerType::Oculus,
        UninstallerType::PowerShell,
    ]
    .iter()
    .map(|t| t.as_str())
    .collect();
    v.sort_unstable();
    v
}

/// `MachineType` enum names sorted, used by the `Is64Bit` target.
pub fn machine_type_names_sorted() -> Vec<&'static str> {
    let mut v = vec!["Unknown", "X86", "X64", "Ia64", "Arm64"];
    v = v
        .into_iter()
        .map(|s| match s {
            "Arm64" => "ARM64",
            other => other,
        })
        .collect();
    v.sort_unstable();
    v
}

// --- FilterCondition ------------------------------------------------------

/// C# `FilterCondition`.
#[derive(Debug, Clone)]
pub struct FilterCondition {
    pub invert_results: bool,
    pub comparison_method: ComparisonMethod,
    pub filter_text: String,
    target_property: &'static ComparisonTargetInfo,
    pub enabled: bool,
}

impl Default for FilterCondition {
    fn default() -> Self {
        Self::new(None, ComparisonMethod::Any, None)
    }
}

impl FilterCondition {
    /// `FilterCondition(string filterText, ComparisonMethod comparisonMethod,
    /// string targetPropertyName)`.
    pub fn new(
        filter_text: Option<&str>,
        comparison_method: ComparisonMethod,
        target_property_name: Option<&str>,
    ) -> Self {
        let filter_text = filter_text.unwrap_or("New condition").to_string();
        let mut condition = Self {
            invert_results: false,
            comparison_method,
            filter_text,
            target_property: all_target_comparison(),
            enabled: true,
        };
        condition.set_target_property_id(target_property_name.unwrap_or(""));
        condition
    }

    pub fn target_property_id(&self) -> String {
        self.target_property.id.unwrap_or("").to_string()
    }

    pub fn set_target_property_id(&mut self, value: &str) {
        if value.is_empty() {
            self.target_property = all_target_comparison();
        } else {
            let found = comparison_targets()
                .iter()
                .find(|x| x.id.is_some_and(|id| id.eq_ignore_ascii_case(value)));
            self.target_property = found.unwrap_or_else(all_target_comparison);
        }
    }

    /// `Clone()` — mirrors the C# implementation bug: only `FilterText`,
    /// `ComparisonMethod` and `TargetProperty` are copied; `InvertResults`
    /// resets to false and `Enabled` to true.
    pub fn clone_condition(&self) -> Self {
        let mut cloned = Self::new(
            Some(&self.filter_text),
            self.comparison_method,
            None,
        );
        cloned.target_property = self.target_property;
        cloned
    }

    /// `TestEntry(ApplicationUninstallerEntry input)`.
    pub fn test_entry(&self, input: &ApplicationUninstallerEntry) -> Option<bool> {
        if !self.enabled {
            return None;
        }

        let mut targets: Vec<Option<String>> = Vec::new();
        if self.target_property.is_all {
            for target in comparison_targets() {
                if target.possible_strings.is_none() {
                    targets.push(target.getter(input));
                }
            }
        } else {
            targets.push(self.target_property.getter(input));
        }

        let mut result: Option<bool> = None;

        for target in targets.into_iter().flatten().filter(|t| !t.is_empty()) {
            match self.comparison_method {
                ComparisonMethod::Equals => {
                    result = Some(eq_ignore_case(&target, &self.filter_text));
                }
                ComparisonMethod::Any => {
                    let lower = target.to_lowercase();
                    result = Some(
                        self.filter_text
                            .split_whitespace()
                            .any(|word| lower.contains(&word.to_lowercase())),
                    );
                }
                ComparisonMethod::StartsWith => {
                    result = Some(target.to_lowercase().starts_with(&self.filter_text.to_lowercase()));
                }
                ComparisonMethod::EndsWith => {
                    result = Some(target.to_lowercase().ends_with(&self.filter_text.to_lowercase()));
                }
                ComparisonMethod::Contains => {
                    result = Some(target.to_lowercase().contains(&self.filter_text.to_lowercase()));
                }
                ComparisonMethod::Regex => {
                    // Invalid patterns throw ArgumentException in .NET and get
                    // swallowed, leaving the previous result untouched.
                    if let Ok(re) = Regex::new(&self.filter_text) {
                        result = Some(re.is_match(&target));
                    }
                }
            }

            if result == Some(true) {
                return Some(!self.invert_results);
            }
        }

        match result {
            None => None,
            Some(v) => Some(if self.invert_results { !v } else { v }),
        }
    }
}

impl std::fmt::Display for FilterCondition {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.filter_text)
    }
}

fn eq_ignore_case(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

// --- Filter ---------------------------------------------------------------

/// Error produced by the `Filter(string, string)` constructor.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FilterError {
    #[error("{message} (Parameter 'filterText')")]
    ArgumentException { message: &'static str },
}

/// C# `Filter`.
#[derive(Debug, Clone)]
pub struct Filter {
    pub name: String,
    pub exclude: bool,
    pub comparison_entries: Vec<FilterCondition>,
    pub enabled: bool,
}

impl Default for Filter {
    fn default() -> Self {
        Self {
            name: "New filter".to_string(),
            exclude: false,
            comparison_entries: Vec::new(),
            enabled: true,
        }
    }
}

impl Filter {
    pub fn new() -> Self {
        Self::default()
    }

    /// `Filter(string name, string filterText)`.
    pub fn with_text(name: Option<&str>, filter_text: Option<&str>) -> Result<Self, FilterError> {
        let mut filter = Self::default();
        if let Some(n) = name {
            if !n.is_empty() {
                filter.name = n.to_string();
            }
        }
        let text = match filter_text {
            Some(t) if !t.is_empty() => t,
            _ => {
                return Err(FilterError::ArgumentException {
                    message: "Value cannot be null or empty",
                })
            }
        };
        if text.contains('\r') || text.contains('\n') {
            return Err(FilterError::ArgumentException {
                message: "Value cannot contain newlines",
            });
        }
        filter.comparison_entries.push(FilterCondition {
            filter_text: text.to_string(),
            ..Default::default()
        });
        Ok(filter)
    }

    /// `Filter(string name, bool exclude, params FilterCondition[] conditions)`.
    /// No validation in the original.
    pub fn with_conditions(
        name: Option<&str>,
        exclude: bool,
        conditions: Vec<FilterCondition>,
    ) -> Self {
        let mut filter = Self::default();
        if let Some(n) = name {
            if !n.is_empty() {
                filter.name = n.to_string();
            }
        }
        filter.exclude = exclude;
        filter.comparison_entries.extend(conditions);
        filter
    }

    /// `TestEntry`.
    pub fn test_entry(&self, input: &ApplicationUninstallerEntry) -> Option<bool> {
        if !self.enabled {
            return None;
        }
        let filtered: Vec<&FilterCondition> = self
            .comparison_entries
            .iter()
            .filter(|x| !x.filter_text.is_empty())
            .collect();
        if filtered.is_empty() {
            return None;
        }
        let tests: Vec<bool> = filtered
            .iter()
            .filter_map(|x| x.test_entry(input))
            .collect();
        if tests.is_empty() {
            return None;
        }
        Some(tests.iter().all(|x| *x))
    }

    pub fn exclude_to_string(exclude: bool) -> &'static str {
        if exclude {
            "Exclude"
        } else {
            "Include"
        }
    }
}

impl std::fmt::Display for Filter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} | {}", self.name, Self::exclude_to_string(self.exclude))
    }
}

// --- UninstallList --------------------------------------------------------

/// Errors from `UninstallList.ReadFromFile` / `SaveToFile`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum UninstallListError {
    #[error("{message} (Parameter 'fileName')")]
    Argument {
        message: &'static str,
    },
    #[error("{0}")]
    InvalidData(String),
    #[error("{0}")]
    Io(String),
}

/// C# `UninstallList`.
#[derive(Debug, Clone)]
pub struct UninstallList {
    pub filters: Vec<Filter>,
    pub enabled: bool,
}

impl Default for UninstallList {
    fn default() -> Self {
        Self {
            filters: Vec::new(),
            enabled: true,
        }
    }
}

impl UninstallList {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_items(items: Vec<Filter>) -> Self {
        let mut list = Self::default();
        list.add_items(items);
        list
    }

    /// `TestEntry`.
    pub fn test_entry(&self, input: &ApplicationUninstallerEntry) -> Option<bool> {
        if !self.enabled || self.filters.is_empty() {
            return None;
        }
        let excludes: Vec<&Filter> = self.filters.iter().filter(|f| f.exclude).collect();
        let includes: Vec<&Filter> = self.filters.iter().filter(|f| !f.exclude).collect();

        let mut excluded: Option<bool> = None;
        for f in &excludes {
            if f.test_entry(input) == Some(true) {
                return Some(false);
            }
            excluded = Some(false);
        }

        let mut included: Option<bool> = None;
        for f in &includes {
            if f.test_entry(input) == Some(true) {
                included = Some(true);
                break;
            }
            included = Some(false);
        }

        if included.is_none() {
            return if excluded.is_some() { Some(true) } else { None };
        }
        included
    }

    /// `AddItems(IEnumerable<string>)`.
    pub fn add_filter_texts(&mut self, items: &[&str]) {
        for x in items {
            if let Ok(f) = Filter::with_text(None, Some(x)) {
                self.filters.push(f);
            }
        }
    }

    /// `Add(Filter item)`.
    pub fn add(&mut self, item: Filter) {
        self.filters.push(item);
    }

    /// `AddItems(IEnumerable<Filter>)`.
    pub fn add_items(&mut self, items: Vec<Filter>) {
        self.filters.extend(items);
    }

    /// `SaveToFile(string fileName)`: UTF-16LE with BOM, CRLF, two-space
    /// indent, `encoding="utf-16"`.
    pub fn save_to_file(&self, file_name: &str) -> Result<(), UninstallListError> {
        let text = self.serialize();
        let mut bytes = Vec::with_capacity(2 + text.len() * 2);
        bytes.push(0xFF);
        bytes.push(0xFE);
        for unit in text.encode_utf16() {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        std::fs::write(file_name, bytes).map_err(|e| UninstallListError::Io(e.to_string()))
    }

    /// Serialize the list body (without the UTF-16 byte order mark).
    pub fn serialize(&self) -> String {
        const DECL: &str = "<?xml version=\"1.0\" encoding=\"utf-16\"?>";
        const ROOT: &str = "<UninstallList xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" xmlns:xsd=\"http://www.w3.org/2001/XMLSchema\">";
        let mut out = String::new();
        out.push_str(DECL);
        out.push_str("\r\n");
        out.push_str(ROOT);
        out.push_str("\r\n");
        if self.filters.is_empty() {
            out.push_str("  <Filters />\r\n");
        } else {
            out.push_str("  <Filters>\r\n");
            for filter in &self.filters {
                out.push_str("    <Filter>\r\n");
                xml::push_element(&mut out, 6, "Name", &filter.name);
                xml::push_element(&mut out, 6, "Exclude", bool_xml(filter.exclude));
                if filter.comparison_entries.is_empty() {
                    out.push_str("      <ComparisonEntries />\r\n");
                } else {
                    out.push_str("      <ComparisonEntries>\r\n");
                    for cond in &filter.comparison_entries {
                        out.push_str("        <FilterCondition>\r\n");
                        xml::push_element(
                            &mut out,
                            10,
                            "InvertResults",
                            bool_xml(cond.invert_results),
                        );
                        xml::push_element(
                            &mut out,
                            10,
                            "ComparisonMethod",
                            cond.comparison_method.as_str(),
                        );
                        xml::push_element(&mut out, 10, "FilterText", &cond.filter_text);
                        let id = cond.target_property_id();
                        if id.is_empty() {
                            xml::push_empty_element(&mut out, 10, "TargetPropertyId");
                        } else {
                            xml::push_element(&mut out, 10, "TargetPropertyId", &id);
                        }
                        xml::push_element(&mut out, 10, "Enabled", bool_xml(cond.enabled));
                        out.push_str("        </FilterCondition>\r\n");
                    }
                    out.push_str("      </ComparisonEntries>\r\n");
                }
                xml::push_element(&mut out, 6, "Enabled", bool_xml(filter.enabled));
                out.push_str("    </Filter>\r\n");
            }
            out.push_str("  </Filters>\r\n");
        }
        xml::push_element(&mut out, 2, "Enabled", bool_xml(self.enabled));
        out.push_str("</UninstallList>");
        out
    }

    /// `ReadFromFile(string fileName)`.
    pub fn read_from_file(file_name: &str) -> Result<Self, UninstallListError> {
        if file_name.trim().is_empty() {
            return Err(UninstallListError::Argument {
                message: "File name cannot be empty.",
            });
        }
        let bytes = std::fs::read(file_name).map_err(|e| UninstallListError::Io(e.to_string()))?;
        if bytes.is_empty() {
            return Err(UninstallListError::InvalidData(
                "The uninstall list file is empty.".to_string(),
            ));
        }
        let text = decode_list_text(&bytes);
        match parse_list(&text) {
            Ok(list) => Ok(list),
            Err(first_error) => {
                let trimmed = text.trim_start_matches(|c| {
                    matches!(c, '\u{FEFF}' | '\u{200B}' | ' ' | '\t' | '\r' | '\n')
                });
                if trimmed.is_empty() {
                    return Err(first_error);
                }
                match parse_list(trimmed) {
                    Ok(list) => Ok(list),
                    Err(second_error) => Err(second_error),
                }
            }
        }
    }
}

fn bool_xml(value: bool) -> &'static str {
    if value {
        "true"
    } else {
        "false"
    }
}

fn decode_list_text(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xFF, 0xFE]) {
        let units: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16_lossy(&units)
    } else if bytes.starts_with(&[0xFE, 0xFF]) {
        let units: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16_lossy(&units)
    } else if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        String::from_utf8_lossy(&bytes[3..]).to_string()
    } else {
        String::from_utf8_lossy(bytes).to_string()
    }
}

fn parse_list(text: &str) -> Result<UninstallList, UninstallListError> {
    use quick_xml::events::Event;

    let mut reader = quick_xml::Reader::from_str(text);
    reader.config_mut().trim_text(false);

    let mut list = UninstallList::default();
    let mut saw_root = false;
    let mut stack: Vec<String> = Vec::new();
    let mut current_filter: Option<Filter> = None;
    let mut current_cond: Option<FilterCondition> = None;
    let mut text_buf = String::new();

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let name = e.local_name().as_ref().to_string();
                if name == "DOCTYPE" {
                    return Err(UninstallListError::InvalidData(
                        "The uninstall list file is not valid XML.".to_string(),
                    ));
                }
                if !saw_root {
                    saw_root = true;
                    if name != "UninstallList" {
                        return Err(UninstallListError::InvalidData(format!(
                            "The file does not contain an uninstall list. Expected root element 'UninstallList' but found '{name}'."
                        )));
                    }
                    stack.push(name);
                    continue;
                }
                match name.as_str() {
                    "Filter" => {
                        current_filter = Some(Filter::default());
                    }
                    "FilterCondition" => {
                        current_cond = Some(FilterCondition::default());
                    }
                    "Name" | "Exclude" | "ComparisonMethod" | "FilterText"
                    | "TargetPropertyId" | "InvertResults" | "Enabled" => {
                        text_buf.clear();
                    }
                    _ => {}
                }
                stack.push(name);
            }
            Ok(Event::Empty(e)) => {
                let name = e.local_name().as_ref().to_string();
                if !saw_root {
                    if name != "UninstallList" {
                        return Err(UninstallListError::InvalidData(format!(
                            "The file does not contain an uninstall list. Expected root element 'UninstallList' but found '{name}'."
                        )));
                    }
                    saw_root = true;
                    continue;
                }
                match name.as_str() {
                    "Filter" => list.filters.push(Filter::default()),
                    "FilterCondition" => {
                        if let Some(f) = current_filter.as_mut() {
                            f.comparison_entries.push(FilterCondition::default());
                        }
                    }
                    "TargetPropertyId" => {
                        if let Some(c) = current_cond.as_mut() {
                            c.set_target_property_id("");
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Text(e)) => {
                let raw = e.as_ref();
                if stack.is_empty() && !saw_root && !raw.chars().all(|c| c.is_whitespace()) {
                    // .NET XmlReader reports leading non-markup data as
                    // "Data at the root level is invalid" with the text start
                    // position rather than a generic malformed-document error.
                    let end = reader_pos(&reader);
                    let start = end.saturating_sub(raw.len());
                    let (line, position) = line_and_position(text, start);
                    return Err(invalid_xml_error(
                        text,
                        start,
                        format!(
                            "Data at the root level is invalid. Line {line}, position {position}."
                        ),
                    ));
                }
                if !stack.is_empty() {
                    text_buf.push_str(e.as_ref());
                }
            }
            Ok(Event::GeneralRef(e)) => {
                if !stack.is_empty() {
                    match e.resolve_char_ref() {
                        Ok(Some(ch)) => text_buf.push(ch),
                        Ok(None) => {
                            if let Some(entity) = quick_xml::escape::resolve_predefined_entity(&e) {
                                text_buf.push_str(entity);
                            } else {
                                return Err(invalid_xml_error(
                                    text,
                                    reader_pos(&reader),
                                    format!("unknown entity &{};", e.as_ref()),
                                ));
                            }
                        }
                        Err(err) => {
                            return Err(invalid_xml_error(
                                text,
                                reader_pos(&reader),
                                err.to_string(),
                            ));
                        }
                    }
                }
            }
            Ok(Event::CData(e)) => {
                let raw = e.as_ref();
                text_buf.push_str(raw);
            }
            Ok(Event::End(e)) => {
                let name = e.local_name().as_ref().to_string();
                stack.pop();
                let parent_ctx = stack.last().cloned().unwrap_or_default();
                match name.as_str() {
                    "Name" => {
                        if let Some(f) = current_filter.as_mut() {
                            f.name = std::mem::take(&mut text_buf);
                        }
                    }
                    "Exclude" => {
                        if let Some(f) = current_filter.as_mut() {
                            f.exclude = parse_bool(&text_buf);
                        }
                    }
                    "ComparisonMethod" => {
                        if let Some(c) = current_cond.as_mut() {
                            if let Some(m) = ComparisonMethod::parse(text_buf.trim()) {
                                c.comparison_method = m;
                            }
                        }
                    }
                    "FilterText" => {
                        if let Some(c) = current_cond.as_mut() {
                            c.filter_text = std::mem::take(&mut text_buf);
                        }
                    }
                    "TargetPropertyId" => {
                        if let Some(c) = current_cond.as_mut() {
                            c.set_target_property_id(&text_buf);
                        }
                    }
                    "InvertResults" => {
                        if let Some(c) = current_cond.as_mut() {
                            c.invert_results = parse_bool(&text_buf);
                        }
                    }
                    "Enabled" => {
                        let value = parse_bool(&text_buf);
                        match parent_ctx.as_str() {
                            "Filter" => {
                                if let Some(f) = current_filter.as_mut() {
                                    f.enabled = value;
                                }
                            }
                            "FilterCondition" => {
                                if let Some(c) = current_cond.as_mut() {
                                    c.enabled = value;
                                }
                            }
                            "UninstallList" => list.enabled = value,
                            _ => {}
                        }
                    }
                    "FilterCondition" => {
                        if let (Some(f), Some(c)) = (current_filter.as_mut(), current_cond.take()) {
                            f.comparison_entries.push(c);
                        }
                    }
                    "Filter" => {
                        if let Some(f) = current_filter.take() {
                            list.filters.push(f);
                        }
                    }
                    _ => {}
                }
                text_buf.clear();
            }
            Ok(Event::Decl(_)) | Ok(Event::Comment(_)) | Ok(Event::PI(_)) | Ok(Event::DocType(_)) => {}
            Ok(Event::Eof) => break,
            Err(err) => {
                return Err(invalid_xml_error(text, reader_pos(&reader), err.to_string()));
            }
        }
    }

    if !saw_root {
        return Err(UninstallListError::InvalidData(
            "The uninstall list file is not valid XML.".to_string(),
        ));
    }

    Ok(list)
}

fn reader_pos(reader: &quick_xml::Reader<&[u8]>) -> usize {
    reader.buffer_position() as usize
}

fn line_and_position(text: &str, pos: usize) -> (usize, usize) {
    let clamped = pos.min(text.len());
    let before = &text[..clamped];
    let line = before.chars().filter(|c| *c == '\n').count() + 1;
    let last_nl = before.rfind('\n').map(|i| i + 1).unwrap_or(0);
    let position = before[last_nl..].chars().count() + 1;
    (line, position)
}

fn invalid_xml_error(text: &str, pos: usize, message: String) -> UninstallListError {
    let (line, position) = line_and_position(text, pos);
    UninstallListError::InvalidData(format!(
        "The uninstall list XML is invalid at line {line}, position {position}: {message}"
    ))
}

fn parse_bool(text: &str) -> bool {
    matches!(text.trim(), "true" | "1")
}

/// Read a list from an arbitrary path (used by tests and the console).
pub fn read_uninstall_list(path: &Path) -> Result<UninstallList, UninstallListError> {
    UninstallList::read_from_file(&path.to_string_lossy())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_entry() -> ApplicationUninstallerEntry {
        let mut e = ApplicationUninstallerEntry::new();
        e.set_display_name(Some("Café <App> + \"quoted\" 'x' & \\ slash"));
        e.publisher = Some("Acme Corp".to_string());
        e.display_version = Some("1.2.3".to_string());
        e.set_uninstall_string(Some("\"C:\\Program Files\\App\\uninst.exe\" /S"));
        e.bundle_provider_key =
            kloc_tools::tools::guid_tools::parse_guid("12345678-1234-1234-1234-123456789012").unwrap();
        e.uninstaller_kind = UninstallerType::Nsis;
        e.install_date = crate::date_time::DateTimeValue::new(2024, 5, 6, 7, 8, 9);
        e
    }

    #[test]
    fn target_list_order_and_names() {
        let targets = comparison_targets();
        let ids: Vec<&str> = targets.iter().map(|t| t.id.unwrap()).collect();
        assert_eq!(
            ids,
            vec![
                "DisplayName",
                "AboutUrl",
                "BundleProviderKey",
                "DisplayVersion",
                "InstallLocation",
                "InstallSource",
                "Is64Bit",
                "IsProtected",
                "IsOrphaned",
                "IsUpdate",
                "IsScriptTweak",
                "IsValid",
                "IsWebBrowser",
                "ModifyPath",
                "Publisher",
                "QuietUninstallString",
                "RegistryKeyName",
                "HasStartups",
                "SystemComponent",
                "UninstallerFullFilename",
                "UninstallerKind",
                "UninstallString",
            ]
        );
        let by_id = |id: &str| targets.iter().find(|t| t.id == Some(id)).unwrap();
        assert_eq!(by_id("Is64Bit").possible_strings.unwrap(), MACHINE_STRINGS);
        assert_eq!(by_id("UninstallerKind").possible_strings.unwrap(), UNINSTALLER_STRINGS);
        assert_eq!(by_id("IsProtected").possible_strings.unwrap(), BOOL_STRINGS);
        assert_eq!(by_id("IsValid").possible_strings.unwrap(), BOOL_STRINGS);
        assert_eq!(by_id("DisplayName").display_name, "Display name");
        assert_eq!(by_id("BundleProviderKey").display_name, "Product code");
        assert_eq!(by_id("AboutUrl").display_name, "Webpage");
        assert_eq!(all_target_comparison().display_name, "All properties");
        assert!(all_target_comparison().id.is_none());
        assert_eq!(targets.iter().filter(|t| t.possible_strings.is_none()).count(), 12);
    }

    #[test]
    fn condition_clone_resets_invert_and_enabled() {
        let mut c = FilterCondition::new(Some("t"), ComparisonMethod::Regex, Some("Publisher"));
        c.invert_results = true;
        c.enabled = false;
        let cloned = c.clone_condition();
        assert_eq!(cloned.filter_text, "t");
        assert_eq!(cloned.comparison_method, ComparisonMethod::Regex);
        assert_eq!(cloned.target_property_id(), "Publisher");
        assert!(!cloned.invert_results);
        assert!(cloned.enabled);
    }

    #[test]
    fn condition_test_entry_matrix() {
        let mut e = sample_entry();
        e.publisher = Some("Acme Corp".to_string());
        // All, Any, multiple words.
        let c = FilterCondition::new(Some("acme"), ComparisonMethod::Any, None);
        assert_eq!(c.test_entry(&e), Some(true));
        // Equals ignore case.
        let c = FilterCondition::new(Some("acme corp"), ComparisonMethod::Equals, Some("Publisher"));
        assert_eq!(c.test_entry(&e), Some(true));
        // Contains miss.
        let c = FilterCondition::new(Some("zzz"), ComparisonMethod::Contains, Some("Publisher"));
        assert_eq!(c.test_entry(&e), Some(false));
        // Inverted.
        let mut c = FilterCondition::new(Some("zzz"), ComparisonMethod::Contains, Some("Publisher"));
        c.invert_results = true;
        assert_eq!(c.test_entry(&e), Some(true));
        // Invalid regex swallowed, result stays None.
        let c = FilterCondition::new(Some("("), ComparisonMethod::Regex, Some("Publisher"));
        assert_eq!(c.test_entry(&e), None);
        // Disabled.
        let mut c = FilterCondition::new(Some("acme"), ComparisonMethod::Any, None);
        c.enabled = false;
        assert_eq!(c.test_entry(&e), None);
        // Bool target: IsProtected "True" contains "true" ignore case.
        e.is_protected = true;
        let c = FilterCondition::new(Some("true"), ComparisonMethod::Contains, Some("IsProtected"));
        assert_eq!(c.test_entry(&e), Some(true));
        // Empty filter text against All -> Contains("") hits first non-empty target.
        let c = FilterCondition::new(Some(""), ComparisonMethod::Contains, None);
        assert_eq!(c.test_entry(&e), Some(true));
        // Unknown target falls back to All.
        let c = FilterCondition::new(Some("zzz_nope"), ComparisonMethod::Contains, Some("Nope"));
        assert_eq!(c.test_entry(&e), Some(false));
    }

    #[test]
    fn filter_constructors() {
        let f = Filter::with_text(Some("fname"), Some("abc")).unwrap();
        assert_eq!(f.name, "fname");
        assert_eq!(f.comparison_entries.len(), 1);
        assert_eq!(f.comparison_entries[0].filter_text, "abc");
        assert_eq!(f.comparison_entries[0].comparison_method, ComparisonMethod::Any);
        assert_eq!(f.to_string(), "fname | Include");

        let default = Filter::new();
        assert_eq!(default.name, "New filter");
        assert_eq!(default.to_string(), "New filter | Include");

        assert_eq!(
            Filter::with_text(None, None).unwrap_err().to_string(),
            "Value cannot be null or empty (Parameter 'filterText')"
        );
        assert_eq!(
            Filter::with_text(None, Some("")).unwrap_err().to_string(),
            "Value cannot be null or empty (Parameter 'filterText')"
        );
        assert_eq!(
            Filter::with_text(None, Some("a\nb")).unwrap_err().to_string(),
            "Value cannot contain newlines (Parameter 'filterText')"
        );
    }

    #[test]
    fn filter_test_entry() {
        let mut e = sample_entry();
        e.publisher = Some("Acme Corp".to_string());
        let f = Filter::with_text(None, Some("acme")).unwrap();
        assert_eq!(f.test_entry(&e), Some(true));
        let mut f = Filter::with_text(None, Some("acme")).unwrap();
        f.enabled = false;
        assert_eq!(f.test_entry(&e), None);
        let f = Filter::with_text(None, Some("nope")).unwrap();
        assert_eq!(f.test_entry(&e), Some(false));
    }

    #[test]
    fn list_test_entry() {
        let e = sample_entry();
        let mut list = UninstallList::new();
        list.add(Filter::with_conditions(
            Some("only exclude"),
            true,
            vec![FilterCondition::new(Some("zzz"), ComparisonMethod::Contains, None)],
        ));
        assert_eq!(list.test_entry(&e), Some(true));

        let mut list = UninstallList::new();
        list.add(Filter::with_conditions(
            Some("ex"),
            true,
            vec![FilterCondition::new(Some("acme"), ComparisonMethod::Contains, Some("Publisher"))],
        ));
        assert_eq!(list.test_entry(&e), Some(false));

        let mut list = UninstallList::new();
        list.add(Filter::with_conditions(
            Some("inc"),
            false,
            vec![FilterCondition::new(Some("zzz"), ComparisonMethod::Contains, None)],
        ));
        assert_eq!(list.test_entry(&e), Some(false));

        assert_eq!(UninstallList::new().test_entry(&e), None);
    }

    #[test]
    fn list_round_trip_utf16() {
        let mut list = UninstallList::new();
        let mut f = Filter::with_conditions(
            Some("fname"),
            false,
            vec![
                {
                    let mut c = FilterCondition::new(Some("abc"), ComparisonMethod::Contains, Some("Publisher"));
                    c.invert_results = true;
                    c
                },
                {
                    let mut c = FilterCondition::new(Some("def"), ComparisonMethod::Any, None);
                    c.enabled = false;
                    c
                },
            ],
        );
        f.enabled = true;
        list.add(f);
        list.add(Filter::with_text(None, Some("ex")).map(|mut f| {
            f.exclude = true;
            f
        }).unwrap());

        let dir = std::env::temp_dir().join(format!("bcu_ul_test_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("list.bcul");
        let file_str = file.to_string_lossy().to_string();
        list.save_to_file(&file_str).unwrap();
        let bytes = std::fs::read(&file).unwrap();
        assert_eq!(&bytes[..2], &[0xFF, 0xFE]);
        let decoded = decode_list_text(&bytes);
        assert_eq!(decoded, list.serialize());
        let loaded = UninstallList::read_from_file(&file_str).unwrap();
        assert_eq!(loaded.filters.len(), 2);
        assert_eq!(loaded.filters[0].name, "fname");
        assert_eq!(loaded.filters[0].comparison_entries.len(), 2);
        assert_eq!(loaded.filters[0].comparison_entries[0].target_property_id(), "Publisher");
        assert_eq!(loaded.filters[0].comparison_entries[0].comparison_method, ComparisonMethod::Contains);
        assert!(loaded.filters[0].comparison_entries[0].invert_results);
        assert_eq!(loaded.filters[0].comparison_entries[1].comparison_method, ComparisonMethod::Any);
        assert!(!loaded.filters[0].comparison_entries[1].enabled);
        assert_eq!(loaded.filters[1].name, "New filter");
        assert!(loaded.filters[1].exclude);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_serialize_empty() {
        let xml = UninstallList::new().serialize();
        assert_eq!(
            xml,
            "<?xml version=\"1.0\" encoding=\"utf-16\"?>\r\n<UninstallList xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" xmlns:xsd=\"http://www.w3.org/2001/XMLSchema\">\r\n  <Filters />\r\n  <Enabled>true</Enabled>\r\n</UninstallList>"
        );
        assert_eq!(xml.encode_utf16().count() * 2 + 2, 432);
    }

    #[test]
    fn read_errors() {
        assert_eq!(
            UninstallList::read_from_file("").unwrap_err().to_string(),
            "File name cannot be empty. (Parameter 'fileName')"
        );
        let dir = std::env::temp_dir().join(format!("bcu_ul_err_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let empty = dir.join("empty");
        std::fs::write(&empty, b"").unwrap();
        assert_eq!(
            UninstallList::read_from_file(&empty.to_string_lossy()).unwrap_err().to_string(),
            "The uninstall list file is empty."
        );
        let other = dir.join("other");
        std::fs::write(&other, b"<Other />").unwrap();
        assert_eq!(
            UninstallList::read_from_file(&other.to_string_lossy()).unwrap_err().to_string(),
            "The file does not contain an uninstall list. Expected root element 'UninstallList' but found 'Other'."
        );
        let garbage = dir.join("garbage");
        std::fs::write(&garbage, b"not a real list").unwrap();
        assert_eq!(
            UninstallList::read_from_file(&garbage.to_string_lossy()).unwrap_err().to_string(),
            "The uninstall list XML is invalid at line 1, position 1: Data at the root level is invalid. Line 1, position 1."
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
