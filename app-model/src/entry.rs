//! Port of `UninstallTools/ApplicationUninstallerEntry.cs`.

use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use kloc_tools::extensions::string_ext::{self, Comparison};
use kloc_tools::io::file_size::FileSize;
use kloc_tools::string_tools;
use kloc_tools::tools::guid_tools::{self, GuidBytes};
use kloc_tools::tools::machine_type::MachineType;
use kloc_tools::tools::registry_tools;

use crate::date_time::DateTimeValue;
use crate::entry_tools;
use crate::icon::IconBitmap;
use crate::junk::containers::IJunkResult;
use crate::notes::CustomNotesManager;
use crate::startup::StartupEntryBase;
use crate::uninstaller_type::UninstallerType;

/// Companies whose suffix is trimmed from `PublisherTrimmed`
/// (`ApplicationUninstallerEntry.CompanyNameEndTrimmers`).
pub const COMPANY_NAME_END_TRIMMERS: &[&str] = &["corp", "corporation", "limited", "inc", "incorporated"];

static NEXT_INSTANCE_ID: AtomicU64 = AtomicU64::new(1);

fn next_instance_id() -> u64 {
    NEXT_INSTANCE_ID.fetch_add(1, Ordering::Relaxed)
}

/// `ApplicationUninstallerEntry.PropertyRelationships`: updating the key
/// property invalidates cached default-value checks for the listed properties.
pub const PROPERTY_RELATIONSHIPS: &[(&str, &[&str])] = &[
    ("UninstallString", &["UninstallerLocation", "UninstallerFullFilename"]),
    ("UninstallerFullFilename", &["UninstallerLocation"]),
    ("RawDisplayName", &["DisplayName"]),
    ("RegistryKeyName", &["RatingId"]),
];

/// Properties whose cached default state changes when `property` is set.
pub fn property_relationships(property: &str) -> &'static [&'static str] {
    for (key, deps) in PROPERTY_RELATIONSHIPS {
        if *key == property {
            return deps;
        }
    }
    &[]
}

/// C# `ApplicationUninstallerEntry`. Mutable setters that have side effects in
/// the original (path cleanup, uninstaller chain, rating fallback) are methods
/// rather than public fields; plain auto-properties are public fields.
#[derive(Debug, Clone)]
pub struct ApplicationUninstallerEntry {
    raw_display_name: Option<String>,

    pub about_url: Option<String>,
    pub bundle_provider_key: GuidBytes,
    pub comment: Option<String>,
    display_icon: Option<String>,
    pub display_version: Option<String>,
    pub estimated_size: FileSize,
    pub install_date: DateTimeValue,
    install_location: Option<String>,
    install_source: Option<String>,
    pub is64_bit: MachineType,
    pub is_protected: bool,
    pub is_registered: bool,
    pub is_orphaned: bool,
    pub is_update: bool,
    pub is_valid: bool,
    pub is_web_browser: bool,
    modify_path: Option<String>,
    pub parent_key_name: Option<String>,
    pub publisher: Option<String>,
    pub quiet_uninstall_string: Option<String>,

    pub cache_id_override: Option<String>,
    rating_id: Option<String>,
    pub registry_key_name: Option<String>,
    pub registry_path: Option<String>,

    pub startup_entries: Vec<StartupEntryBase>,
    pub system_component: bool,

    uninstaller_full_filename: Option<String>,
    pub uninstaller_kind: UninstallerType,
    uninstaller_location: Option<String>,
    uninstall_string: Option<String>,

    certificate: Option<Vec<u8>>,
    certificate_gotten: bool,
    certificate_valid: Option<bool>,

    pub sorted_executables: Option<Vec<String>>,

    /// `IconBitmap` (internal in C#). Never serialized.
    pub icon_bitmap: Option<IconBitmap>,

    /// `[XmlIgnore] internal readonly List<IJunkResult> AdditionalJunk`.
    pub additional_junk: Vec<Arc<dyn IJunkResult>>,

    /// Reference identity surrogate (`Application` grouping, similar-name test).
    pub instance_id: u64,
}

impl Default for ApplicationUninstallerEntry {
    fn default() -> Self {
        Self {
            raw_display_name: None,
            about_url: None,
            bundle_provider_key: guid_tools::EMPTY,
            comment: None,
            display_icon: None,
            display_version: None,
            estimated_size: FileSize::EMPTY,
            install_date: DateTimeValue::MIN_VALUE,
            install_location: None,
            install_source: None,
            is64_bit: MachineType::Unknown,
            is_protected: false,
            is_registered: false,
            is_orphaned: false,
            is_update: false,
            is_valid: false,
            is_web_browser: false,
            modify_path: None,
            parent_key_name: None,
            publisher: None,
            quiet_uninstall_string: None,
            cache_id_override: None,
            rating_id: None,
            registry_key_name: None,
            registry_path: None,
            startup_entries: Vec::new(),
            system_component: false,
            uninstaller_full_filename: None,
            uninstaller_kind: UninstallerType::Unknown,
            uninstaller_location: None,
            uninstall_string: None,
            certificate: None,
            certificate_gotten: false,
            certificate_valid: None,
            sorted_executables: None,
            icon_bitmap: None,
            additional_junk: Vec::new(),
            instance_id: next_instance_id(),
        }
    }
}

impl ApplicationUninstallerEntry {
    pub fn new() -> Self {
        Self::default()
    }

    /// `DisplayName` getter: falls back to `RegistryKeyName` when
    /// `RawDisplayName` is null or empty; never null in the original.
    pub fn display_name(&self) -> String {
        self.display_name_ref().to_string()
    }

    /// Borrowed form of [`Self::display_name`] for hot comparison loops.
    pub fn display_name_ref(&self) -> &str {
        match &self.raw_display_name {
            Some(raw) if !raw.is_empty() => raw.as_str(),
            _ => self.registry_key_name.as_deref().unwrap_or(""),
        }
    }

    /// `DisplayName` setter (writes `RawDisplayName`).
    pub fn set_display_name(&mut self, value: Option<&str>) {
        self.raw_display_name = value.map(str::to_string);
    }

    /// `RawDisplayName` internal property.
    pub fn raw_display_name(&self) -> Option<&str> {
        self.raw_display_name.as_deref()
    }

    pub fn set_raw_display_name(&mut self, value: Option<&str>) {
        self.raw_display_name = value.map(str::to_string);
    }

    pub fn display_name_trimmed(&self) -> String {
        string_tools::strip_string_from_version_number(self.display_name_ref())
    }

    pub fn publisher_trimmed(&self) -> String {
        match &self.publisher {
            None => String::new(),
            Some(p) if p.is_empty() => String::new(),
            Some(p) => string_ext::extended_trim_end_any(
                &p.replace("(R)", ""),
                COMPANY_NAME_END_TRIMMERS,
                Comparison::CurrentCultureIgnoreCase,
            ),
        }
    }

    pub fn quiet_uninstall_possible(&self) -> bool {
        self.quiet_uninstall_string
            .as_deref()
            .map(|s| !s.is_empty())
            .unwrap_or(false)
            || (self.uninstaller_kind == UninstallerType::Msiexec
                && self.bundle_provider_key != guid_tools::EMPTY)
    }

    pub fn uninstall_possible(&self) -> bool {
        self.uninstall_string
            .as_deref()
            .map(|s| !s.is_empty())
            .unwrap_or(false)
    }

    /// `CustomNote` getter: `CustomNotesManager.GetNote(GetCacheId())`.
    pub fn custom_note(&self) -> String {
        CustomNotesManager::get_note(self.get_cache_id().as_deref())
    }

    /// `CustomNote` setter: `CustomNotesManager.SetNote(GetCacheId(), value)`.
    pub fn set_custom_note(&mut self, note: Option<&str>) {
        CustomNotesManager::set_note(self.get_cache_id().as_deref(), note);
    }

    pub fn display_icon(&self) -> Option<&str> {
        self.display_icon.as_deref()
    }

    pub fn set_display_icon(&mut self, value: Option<&str>) {
        self.display_icon = cleanup_path(value, true);
    }

    pub fn install_location(&self) -> Option<&str> {
        self.install_location.as_deref()
    }

    pub fn set_install_location(&mut self, value: Option<&str>) {
        self.install_location = cleanup_path(value, false);
    }

    pub fn install_source(&self) -> Option<&str> {
        self.install_source.as_deref()
    }

    pub fn set_install_source(&mut self, value: Option<&str>) {
        self.install_source = cleanup_path(value, false);
    }

    pub fn modify_path(&self) -> Option<&str> {
        self.modify_path.as_deref()
    }

    pub fn set_modify_path(&mut self, value: Option<&str>) {
        self.modify_path = cleanup_path(value, false);
    }

    /// `IsScriptTweak`: `RatingId` starts with `Tweak-` (ordinal ignore case).
    pub fn is_script_tweak(&self) -> bool {
        match self.rating_id() {
            Some(rid) if !rid.is_empty() => rid.to_ascii_lowercase().starts_with("tweak-"),
            _ => false,
        }
    }

    /// `GetCacheId`.
    pub fn get_cache_id(&self) -> Option<String> {
        if let Some(override_id) = &self.cache_id_override {
            if !override_id.is_empty() {
                return Some(override_id.clone());
            }
        }
        if let Some(rid) = self.rating_id() {
            if !rid.is_empty() {
                return Some(rid);
            }
        }
        let display_name = self.display_name();
        if !display_name.is_empty() {
            if let Some(location) = &self.install_location {
                if !location.is_empty() {
                    return Some(format!("{display_name}{location}"));
                }
            }
        }
        None
    }

    /// `RatingId` getter: explicit `_ratingId`, else `RegistryKeyName`.
    pub fn rating_id(&self) -> Option<String> {
        if let Some(rid) = &self.rating_id {
            if !rid.is_empty() {
                return Some(rid.clone());
            }
        }
        match &self.registry_key_name {
            Some(name) if !name.is_empty() => Some(name.clone()),
            _ => None,
        }
    }

    /// Borrowed form of [`Self::rating_id`] for hot comparison loops.
    pub fn rating_id_ref(&self) -> Option<&str> {
        if let Some(rid) = &self.rating_id {
            if !rid.is_empty() {
                return Some(rid.as_str());
            }
        }
        match &self.registry_key_name {
            Some(name) if !name.is_empty() => Some(name.as_str()),
            _ => None,
        }
    }

    pub fn set_rating_id(&mut self, value: Option<&str>) {
        self.rating_id = value.map(str::to_string);
    }

    pub fn has_startups(&self) -> bool {
        !self.startup_entries.is_empty()
    }

    pub fn uninstaller_full_filename(&self) -> Option<&str> {
        self.uninstaller_full_filename.as_deref()
    }

    /// `UninstallerFullFilename` setter chain:
    /// `UninstallerLocation = ExtractDirectoryName(value) ?? UninstallerLocation ?? ""`.
    pub fn set_uninstaller_full_filename(&mut self, value: Option<&str>) {
        self.uninstaller_full_filename = value.map(str::to_string);
        let extracted = entry_tools::extract_directory_name(self.uninstaller_full_filename.as_deref());
        self.uninstaller_location = Some(match extracted {
            Some(dir) => dir,
            None => self
                .uninstaller_location
                .take()
                .unwrap_or_default(),
        });
    }

    pub fn uninstaller_location(&self) -> Option<&str> {
        self.uninstaller_location.as_deref()
    }

    pub fn set_uninstaller_location(&mut self, value: Option<&str>) {
        self.uninstaller_location = value.map(str::to_string);
    }

    pub fn uninstall_string(&self) -> &str {
        self.uninstall_string.as_deref().unwrap_or("")
    }

    pub fn uninstall_string_opt(&self) -> Option<&str> {
        self.uninstall_string.as_deref()
    }

    /// `UninstallString` setter chain: sets `UninstallerFullFilename` to
    /// `ExtractFullFilename(value) ?? current ?? ""`.
    pub fn set_uninstall_string(&mut self, value: Option<&str>) {
        self.uninstall_string = value.map(str::to_string);
        let extracted = entry_tools::extract_full_filename(self.uninstall_string.as_deref());
        let full = match extracted {
            Some(f) => f,
            None => self
                .uninstaller_full_filename
                .clone()
                .unwrap_or_default(),
        };
        self.set_uninstaller_full_filename(Some(&full));
    }

    /// `IsInstallLocationValid`: non-empty trimmed location not equal to any
    /// configured Program Files directory.
    pub fn is_install_location_valid(&self) -> bool {
        let location = match &self.install_location {
            Some(l) => l,
            None => return false,
        };
        if location.trim().is_empty() {
            return false;
        }
        !crate::config::UninstallToolsGlobalConfig::get_all_program_files()
            .iter()
            .any(|x| kloc_tools::tools::path_tools::paths_equal(x, location))
    }

    /// `GetCertificate`: stored certificate bytes, if `SetCertificate` was called.
    /// `CertificateGetter.TryGetCertificate` is wired by the engine crate.
    pub fn get_certificate(&self) -> Option<&[u8]> {
        self.certificate.as_deref()
    }

    pub fn set_certificate(&mut self, certificate: Option<Vec<u8>>) {
        self.certificate_gotten = true;
        self.certificate = certificate;
        self.certificate_valid = None;
    }

    /// `SetCertificate(X509Certificate2 c, bool v)`.
    pub fn set_certificate_with_validity(&mut self, certificate: Option<Vec<u8>>, valid: Option<bool>) {
        self.certificate_gotten = true;
        self.certificate = certificate;
        self.certificate_valid = valid;
    }

    /// `IsCertificateValid(bool onlyStored)`. Validity is computed by the
    /// engine when the certificate is loaded; null means unknown.
    pub fn is_certificate_valid(&self, only_stored: bool) -> Option<bool> {
        let _ = only_stored;
        self.certificate_valid
    }

    /// `_certificateGotten`: whether `GetCertificate` already attempted a lookup.
    pub fn certificate_gotten(&self) -> bool {
        self.certificate_gotten
    }

    /// `GetSortedExecutables`: stable `OrderBy(x => x.Equals(fullFilename,
    /// InvariantCultureIgnoreCase))` — non-equal first, then equal.
    pub fn get_sorted_executables(&self) -> Vec<String> {
        let list = match &self.sorted_executables {
            Some(l) => l,
            None => return Vec::new(),
        };
        let full = match &self.uninstaller_full_filename {
            Some(f) if !f.is_empty() => f.as_str(),
            _ => return list.clone(),
        };
        let full_lower = full.to_lowercase();
        let mut not_equal = Vec::with_capacity(list.len());
        let mut equal = Vec::new();
        for item in list {
            if item.to_lowercase() == full_lower {
                equal.push(item.clone());
            } else {
                not_equal.push(item.clone());
            }
        }
        not_equal.extend(equal);
        not_equal
    }

    /// `GetAboutUri`.
    pub fn get_about_uri(&self) -> Option<String> {
        let temp = self.about_url.as_deref()?;
        if temp.is_empty() {
            return None;
        }
        let lower = temp.to_lowercase();
        let replacement = if temp.starts_with("www.") {
            "http://www."
        } else {
            ""
        };
        let candidate = lower.replace("www.", replacement);
        if is_absolute_uri(&candidate) {
            Some(candidate)
        } else {
            None
        }
    }

    /// `OpenRegKey()`: read-only handle for `RegistryPath`.
    pub fn open_reg_key(&self) -> Option<winreg::RegKey> {
        let path = self.registry_path.as_deref()?;
        registry_tools::open_registry_key_read(path).ok()
    }

    /// `OpenRegKey(bool writable)`.
    pub fn open_reg_key_writable(&self, writable: bool) -> Option<winreg::RegKey> {
        let path = self.registry_path.as_deref()?;
        registry_tools::open_registry_key(path, writable).ok()
    }

    /// `RegKeyStillExists`.
    pub fn reg_key_still_exists(&self) -> bool {
        let path = match &self.registry_path {
            Some(p) if !p.is_empty() => p,
            _ => return false,
        };
        registry_tools::open_registry_key_read(path).is_ok()
    }

    /// `GetInstallDateString`.
    pub fn get_install_date_string(&self) -> String {
        if self.install_date.is_min_value() {
            String::new()
        } else {
            self.install_date.to_short_date_string()
        }
    }

    /// `ToLongString`: `DisplayName | Publisher | DisplayVersion |
    /// InstallDate | EstimatedSize | RegistryPath | UninstallerKind |
    /// UninstallString | QuietUninstallString | Comment`.
    pub fn to_long_string(&self) -> String {
        let mut sb = String::new();
        sb.push_str(&self.display_name());
        sb.push_str(&format!(" | {}", opt(&self.publisher)));
        sb.push_str(&format!(" | {}", opt(&self.display_version)));
        sb.push_str(&format!(" | {}", self.get_install_date_string()));
        sb.push_str(&format!(" | {}", self.estimated_size));
        sb.push_str(&format!(" | {}", opt(&self.registry_path)));
        sb.push_str(&format!(" | {}", self.uninstaller_kind));
        sb.push_str(&format!(" | {}", opt(&self.uninstall_string)));
        sb.push_str(&format!(" | {}", opt(&self.quiet_uninstall_string)));
        sb.push_str(&format!(" | {}", opt(&self.comment)));
        sb
    }

    /// `ToString`: `DisplayName | Publisher | DisplayVersion |
    /// UninstallString | Comment`.
    pub fn to_display_string(&self) -> String {
        let mut sb = String::new();
        sb.push_str(&self.display_name());
        sb.push_str(&format!(" | {}", opt(&self.publisher)));
        sb.push_str(&format!(" | {}", opt(&self.display_version)));
        sb.push_str(&format!(" | {}", opt(&self.uninstall_string)));
        sb.push_str(&format!(" | {}", opt(&self.comment)));
        sb
    }
}

fn opt(value: &Option<String>) -> &str {
    value.as_deref().unwrap_or("")
}

/// C# `Uri(temp, UriKind.Absolute)` acceptance check: an absolute URI has a
/// scheme of `[A-Za-z][A-Za-z0-9+.-]*` followed by `:`.
fn is_absolute_uri(value: &str) -> bool {
    let idx = match value.find(':') {
        Some(i) => i,
        None => return false,
    };
    if idx == 0 {
        return false;
    }
    let scheme = &value[..idx];
    let mut chars = scheme.chars();
    match chars.next() {
        Some(c) if c.is_ascii_alphabetic() => {}
        _ => return false,
    }
    let valid_scheme = chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
    if !valid_scheme {
        return false;
    }
    let rest = &value[idx + 1..];
    !rest.is_empty()
}

/// `ApplicationUninstallerEntry.CleanupPath`.
pub fn cleanup_path(path: Option<&str>, is_filename: bool) -> Option<String> {
    let path = path?;
    if path.is_empty() {
        return None;
    }
    if !is_filename {
        let trimmed = path.trim_matches(|c| matches!(c, '"' | ' ' | '\'' | '\\' | '/'));
        // .NET 8 Path.GetInvalidPathChars(): control chars plus `|`.
        let has_invalid_path_char = trimmed
            .chars()
            .any(|c| (c as u32) < 32 || c == '|');
        if !has_invalid_path_char {
            return Some(trimmed.to_string());
        }
    }
    let mut path = path.to_string();
    if let Ok(cmd) = kloc_tools::tools::process_tools::separate_args_from_command(&path) {
        path = cmd.file_name;
        if !is_filename && path.contains('.') && !Path::new(&path).is_dir() {
            return entry_tools::get_directory_name(&path);
        }
    }
    Some(path.trim_end_matches('\\').to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_name_falls_back_to_registry_key_name() {
        let mut e = ApplicationUninstallerEntry::new();
        assert_eq!(e.display_name(), "");
        e.set_display_name(Some(""));
        e.registry_key_name = Some("RegKey".to_string());
        assert_eq!(e.display_name(), "RegKey");
        e.set_display_name(Some("Real Name"));
        assert_eq!(e.display_name(), "Real Name");
    }

    #[test]
    fn uninstall_string_chains_to_location() {
        let mut e = ApplicationUninstallerEntry::new();
        e.set_uninstall_string(Some("\"C:\\Program Files\\App\\uninst.exe\" /S"));
        assert_eq!(e.uninstaller_full_filename(), Some("C:\\Program Files\\App\\uninst.exe"));
        assert_eq!(e.uninstaller_location(), Some("C:\\Program Files\\App"));
        // Empty string keeps the previous full filename and location.
        e.set_uninstall_string(Some(""));
        assert_eq!(e.uninstaller_full_filename(), Some("C:\\Program Files\\App\\uninst.exe"));
        assert_eq!(e.uninstaller_location(), Some("C:\\Program Files\\App"));
    }

    #[test]
    fn uninstaller_full_filename_sets_location() {
        let mut e = ApplicationUninstallerEntry::new();
        e.set_uninstaller_full_filename(Some("C:\\Tools\\remove.exe"));
        assert_eq!(e.uninstaller_location(), Some("C:\\Tools"));
        e.set_uninstaller_location(Some("D:\\Keep"));
        // Root-only filename has no directory name -> keeps existing location.
        e.set_uninstaller_full_filename(Some("remove.exe"));
        assert_eq!(e.uninstaller_location(), Some("D:\\Keep"));
    }

    #[test]
    fn cache_id_priority_and_rating_fallback() {
        let mut e = ApplicationUninstallerEntry::new();
        assert_eq!(e.get_cache_id(), None);
        e.registry_key_name = Some("Key".to_string());
        assert_eq!(e.rating_id().as_deref(), Some("Key"));
        assert_eq!(e.get_cache_id().as_deref(), Some("Key"));
        e.set_rating_id(Some("Rating"));
        assert_eq!(e.get_cache_id().as_deref(), Some("Rating"));
        e.cache_id_override = Some("Override".to_string());
        assert_eq!(e.get_cache_id().as_deref(), Some("Override"));
    }

    #[test]
    fn cleanup_path_matches_csharp_shapes() {
        assert_eq!(cleanup_path(None, false), None);
        assert_eq!(cleanup_path(Some(""), false), None);
        assert_eq!(cleanup_path(Some("\"C:\\App\\\" "), false).as_deref(), Some("C:\\App"));
        // .NET 8's invalid-path set has no quote, so directory cleanup takes
        // the fast path and only trims the outer quotes.
        assert_eq!(
            cleanup_path(Some("\"C:\\App\\uninst.exe\" /S"), false).as_deref(),
            Some("C:\\App\\uninst.exe\" /S")
        );
        assert_eq!(
            cleanup_path(
                Some("C:\\ProgramData\\Package Cache\\{g}\\vcredist_x86.exe\" /modify"),
                false
            )
            .as_deref(),
            Some("C:\\ProgramData\\Package Cache\\{g}\\vcredist_x86.exe\" /modify")
        );
        assert_eq!(
            cleanup_path(Some("\"C:\\App\\uninst.exe\" /S"), true).as_deref(),
            Some("C:\\App\\uninst.exe")
        );
        assert_eq!(
            cleanup_path(Some("C:\\App\\icon.exe,0"), true).as_deref(),
            Some("C:\\App\\icon.exe")
        );
    }

    #[test]
    fn script_tweak_and_sorted_executables() {
        let mut e = ApplicationUninstallerEntry::new();
        e.set_rating_id(Some("tweak-something"));
        assert!(e.is_script_tweak());
        e.set_rating_id(Some("Tweak-"));
        assert!(e.is_script_tweak());
        e.set_rating_id(Some("Other"));
        assert!(!e.is_script_tweak());

        let mut e = ApplicationUninstallerEntry::new();
        e.set_uninstall_string(Some("C:\\App\\uninst.exe"));
        e.sorted_executables = Some(vec![
            "C:\\App\\main.exe".to_string(),
            "C:\\App\\uninst.exe".to_string(),
            "C:\\App\\helper.exe".to_string(),
        ]);
        assert_eq!(
            e.get_sorted_executables(),
            vec![
                "C:\\App\\main.exe".to_string(),
                "C:\\App\\helper.exe".to_string(),
                "C:\\App\\uninst.exe".to_string()
            ]
        );
    }

    #[test]
    fn about_uri_lowercases_and_fixes_www() {
        let mut e = ApplicationUninstallerEntry::new();
        assert_eq!(e.get_about_uri(), None);
        // C# checks StartsWith on the original (not yet lowercased) value.
        e.about_url = Some("WWW.Example.COM/Path".to_string());
        assert_eq!(e.get_about_uri(), None);
        e.about_url = Some("www.Example.COM/Path".to_string());
        assert_eq!(e.get_about_uri().as_deref(), Some("http://www.example.com/path"));
        e.about_url = Some("https://Example.com".to_string());
        assert_eq!(e.get_about_uri().as_deref(), Some("https://example.com"));
        e.about_url = Some("not a uri".to_string());
        assert_eq!(e.get_about_uri(), None);
    }

    #[test]
    fn long_string_format() {
        let mut e = ApplicationUninstallerEntry::new();
        e.set_display_name(Some("App".into()));
        e.publisher = Some("Pub".to_string());
        e.display_version = Some("1.0".to_string());
        e.registry_path = Some("HKCU\\Software\\App".to_string());
        e.uninstaller_kind = UninstallerType::Nsis;
        e.set_uninstall_string(Some("\"C:\\App\\u.exe\" /S".into()));
        let long = e.to_long_string();
        assert!(long.starts_with("App | Pub | 1.0 |  |  | HKCU\\Software\\App | Nsis | \"C:\\App\\u.exe\" /S |  | "));
        assert_eq!(
            e.to_display_string(),
            "App | Pub | 1.0 | \"C:\\App\\u.exe\" /S | "
        );
    }

    #[test]
    fn publisher_trimmed_removes_registered_mark_and_suffixes() {
        let mut e = ApplicationUninstallerEntry::new();
        e.publisher = Some("Acme Corp".to_string());
        assert_eq!(e.publisher_trimmed(), "Acme");
        e.publisher = Some("Widgets (R) Inc.".to_string());
        // ExtendedTrimEndAny trims trailing spaces, commas, dots before suffixes.
        assert_eq!(e.publisher_trimmed(), "Widgets");
        e.publisher = None;
        assert_eq!(e.publisher_trimmed(), "");
    }
}
