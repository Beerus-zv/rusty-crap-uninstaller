//! Reflection-equivalent property bridge used by `InfoAdderManager`.
//!
//! C# walks `typeof(ApplicationUninstallerEntry).GetProperties(...)` and
//! compares values against a freshly constructed entry. The Rust port keeps the
//! same property list (declaration order, bool properties excluded) behind an
//! enum so the manager can cache default-value checks and copy merged data
//! with identical rules.

use app_model::config::UninstallToolsGlobalConfig;
use app_model::date_time::DateTimeValue;
use app_model::entry::ApplicationUninstallerEntry;
use app_model::icon::IconBitmap;
use app_model::startup::StartupEntryBase;
use app_model::uninstaller_type::UninstallerType;
use kloc_tools::io::file_size::FileSize;
use kloc_tools::tools::guid_tools::{self, GuidBytes};
use kloc_tools::tools::machine_type::MachineType;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(usize)]
pub enum PropId {
    DisplayName,
    AboutUrl,
    BundleProviderKey,
    Comment,
    CustomNote,
    DisplayIcon,
    DisplayVersion,
    EstimatedSize,
    InstallDate,
    InstallLocation,
    InstallSource,
    Is64Bit,
    ModifyPath,
    ParentKeyName,
    Publisher,
    QuietUninstallString,
    RatingId,
    RegistryKeyName,
    RegistryPath,
    StartupEntries,
    UninstallerFullFilename,
    UninstallerKind,
    UninstallerLocation,
    UninstallString,
    RawDisplayName,
    IconBitmap,
    SortedExecutables,
}

/// Declaration order of the C# properties (metadata order drives
/// `CopyMissingInformation` iteration).
pub const ALL_PROPERTIES: &[PropId] = &[
    PropId::DisplayName,
    PropId::AboutUrl,
    PropId::BundleProviderKey,
    PropId::Comment,
    PropId::CustomNote,
    PropId::DisplayIcon,
    PropId::DisplayVersion,
    PropId::EstimatedSize,
    PropId::InstallDate,
    PropId::InstallLocation,
    PropId::InstallSource,
    PropId::Is64Bit,
    PropId::ModifyPath,
    PropId::ParentKeyName,
    PropId::Publisher,
    PropId::QuietUninstallString,
    PropId::RatingId,
    PropId::RegistryKeyName,
    PropId::RegistryPath,
    PropId::StartupEntries,
    PropId::UninstallerFullFilename,
    PropId::UninstallerKind,
    PropId::UninstallerLocation,
    PropId::UninstallString,
    PropId::RawDisplayName,
    PropId::IconBitmap,
    PropId::SortedExecutables,
];

impl PropId {
    /// C# property name (`nameof(...)`).
    pub fn name(self) -> &'static str {
        match self {
            PropId::DisplayName => "DisplayName",
            PropId::AboutUrl => "AboutUrl",
            PropId::BundleProviderKey => "BundleProviderKey",
            PropId::Comment => "Comment",
            PropId::CustomNote => "CustomNote",
            PropId::DisplayIcon => "DisplayIcon",
            PropId::DisplayVersion => "DisplayVersion",
            PropId::EstimatedSize => "EstimatedSize",
            PropId::InstallDate => "InstallDate",
            PropId::InstallLocation => "InstallLocation",
            PropId::InstallSource => "InstallSource",
            PropId::Is64Bit => "Is64Bit",
            PropId::ModifyPath => "ModifyPath",
            PropId::ParentKeyName => "ParentKeyName",
            PropId::Publisher => "Publisher",
            PropId::QuietUninstallString => "QuietUninstallString",
            PropId::RatingId => "RatingId",
            PropId::RegistryKeyName => "RegistryKeyName",
            PropId::RegistryPath => "RegistryPath",
            PropId::StartupEntries => "StartupEntries",
            PropId::UninstallerFullFilename => "UninstallerFullFilename",
            PropId::UninstallerKind => "UninstallerKind",
            PropId::UninstallerLocation => "UninstallerLocation",
            PropId::UninstallString => "UninstallString",
            PropId::RawDisplayName => "RawDisplayName",
            PropId::IconBitmap => "IconBitmap",
            PropId::SortedExecutables => "SortedExecutables",
        }
    }

    pub const COUNT: usize = ALL_PROPERTIES.len();

    #[inline]
    pub fn index(self) -> usize {
        self as usize
    }

    pub fn from_name(name: &str) -> Option<PropId> {
        Some(match name {
            "DisplayName" => PropId::DisplayName,
            "AboutUrl" => PropId::AboutUrl,
            "BundleProviderKey" => PropId::BundleProviderKey,
            "Comment" => PropId::Comment,
            "CustomNote" => PropId::CustomNote,
            "DisplayIcon" => PropId::DisplayIcon,
            "DisplayVersion" => PropId::DisplayVersion,
            "EstimatedSize" => PropId::EstimatedSize,
            "InstallDate" => PropId::InstallDate,
            "InstallLocation" => PropId::InstallLocation,
            "InstallSource" => PropId::InstallSource,
            "Is64Bit" => PropId::Is64Bit,
            "ModifyPath" => PropId::ModifyPath,
            "ParentKeyName" => PropId::ParentKeyName,
            "Publisher" => PropId::Publisher,
            "QuietUninstallString" => PropId::QuietUninstallString,
            "RatingId" => PropId::RatingId,
            "RegistryKeyName" => PropId::RegistryKeyName,
            "RegistryPath" => PropId::RegistryPath,
            "StartupEntries" => PropId::StartupEntries,
            "UninstallerFullFilename" => PropId::UninstallerFullFilename,
            "UninstallerKind" => PropId::UninstallerKind,
            "UninstallerLocation" => PropId::UninstallerLocation,
            "UninstallString" => PropId::UninstallString,
            "RawDisplayName" => PropId::RawDisplayName,
            "IconBitmap" => PropId::IconBitmap,
            "SortedExecutables" => PropId::SortedExecutables,
            _ => return None,
        })
    }

    /// Properties grouped by `Key.Contains("uninstall", OrdinalIgnoreCase)` with
    /// `UninstallerKind` removed from the grouping.
    pub fn is_uninstaller_property(self) -> bool {
        matches!(
            self,
            PropId::QuietUninstallString
                | PropId::UninstallerFullFilename
                | PropId::UninstallerLocation
                | PropId::UninstallString
        )
    }
}

#[derive(Debug, Clone)]
pub enum PropValue {
    Str(Option<String>),
    Guid(GuidBytes),
    FileSize(FileSize),
    Date(DateTimeValue),
    Machine(MachineType),
    Kind(UninstallerType),
    Sorted(Option<Vec<String>>),
    Icon(Option<IconBitmap>),
    Startups(Vec<StartupEntryBase>),
}

pub fn get_prop(entry: &ApplicationUninstallerEntry, id: PropId) -> PropValue {
    match id {
        PropId::DisplayName => PropValue::Str(Some(entry.display_name())),
        PropId::AboutUrl => PropValue::Str(entry.about_url.clone()),
        PropId::BundleProviderKey => PropValue::Guid(entry.bundle_provider_key),
        PropId::Comment => PropValue::Str(entry.comment.clone()),
        PropId::CustomNote => PropValue::Str(Some(entry.custom_note())),
        PropId::DisplayIcon => PropValue::Str(entry.display_icon().map(str::to_string)),
        PropId::DisplayVersion => PropValue::Str(entry.display_version.clone()),
        PropId::EstimatedSize => PropValue::FileSize(entry.estimated_size),
        PropId::InstallDate => PropValue::Date(entry.install_date),
        PropId::InstallLocation => PropValue::Str(entry.install_location().map(str::to_string)),
        PropId::InstallSource => PropValue::Str(entry.install_source().map(str::to_string)),
        PropId::Is64Bit => PropValue::Machine(entry.is64_bit),
        PropId::ModifyPath => PropValue::Str(entry.modify_path().map(str::to_string)),
        PropId::ParentKeyName => PropValue::Str(entry.parent_key_name.clone()),
        PropId::Publisher => PropValue::Str(entry.publisher.clone()),
        PropId::QuietUninstallString => PropValue::Str(entry.quiet_uninstall_string.clone()),
        PropId::RatingId => PropValue::Str(entry.rating_id()),
        PropId::RegistryKeyName => PropValue::Str(entry.registry_key_name.clone()),
        PropId::RegistryPath => PropValue::Str(entry.registry_path.clone()),
        PropId::StartupEntries => PropValue::Startups(entry.startup_entries.clone()),
        PropId::UninstallerFullFilename => {
            PropValue::Str(entry.uninstaller_full_filename().map(str::to_string))
        }
        PropId::UninstallerKind => PropValue::Kind(entry.uninstaller_kind),
        PropId::UninstallerLocation => {
            PropValue::Str(entry.uninstaller_location().map(str::to_string))
        }
        PropId::UninstallString => PropValue::Str(entry.uninstall_string_opt().map(str::to_string)),
        PropId::RawDisplayName => PropValue::Str(entry.raw_display_name().map(str::to_string)),
        PropId::IconBitmap => PropValue::Icon(entry.icon_bitmap.clone()),
        PropId::SortedExecutables => PropValue::Sorted(entry.sorted_executables.clone()),
    }
}

pub fn set_prop(entry: &mut ApplicationUninstallerEntry, id: PropId, value: PropValue) {
    match (id, value) {
        (PropId::DisplayName, PropValue::Str(v)) => entry.set_display_name(v.as_deref()),
        (PropId::AboutUrl, PropValue::Str(v)) => entry.about_url = v,
        (PropId::BundleProviderKey, PropValue::Guid(v)) => entry.bundle_provider_key = v,
        (PropId::Comment, PropValue::Str(v)) => entry.comment = v,
        (PropId::CustomNote, PropValue::Str(v)) => entry.set_custom_note(v.as_deref()),
        (PropId::DisplayIcon, PropValue::Str(v)) => entry.set_display_icon(v.as_deref()),
        (PropId::DisplayVersion, PropValue::Str(v)) => entry.display_version = v,
        (PropId::EstimatedSize, PropValue::FileSize(v)) => entry.estimated_size = v,
        (PropId::InstallDate, PropValue::Date(v)) => entry.install_date = v,
        (PropId::InstallLocation, PropValue::Str(v)) => entry.set_install_location(v.as_deref()),
        (PropId::InstallSource, PropValue::Str(v)) => entry.set_install_source(v.as_deref()),
        (PropId::Is64Bit, PropValue::Machine(v)) => entry.is64_bit = v,
        (PropId::ModifyPath, PropValue::Str(v)) => entry.set_modify_path(v.as_deref()),
        (PropId::ParentKeyName, PropValue::Str(v)) => entry.parent_key_name = v,
        (PropId::Publisher, PropValue::Str(v)) => entry.publisher = v,
        (PropId::QuietUninstallString, PropValue::Str(v)) => entry.quiet_uninstall_string = v,
        (PropId::RatingId, PropValue::Str(v)) => entry.set_rating_id(v.as_deref()),
        (PropId::RegistryKeyName, PropValue::Str(v)) => entry.registry_key_name = v,
        (PropId::RegistryPath, PropValue::Str(v)) => entry.registry_path = v,
        (PropId::StartupEntries, PropValue::Startups(v)) => entry.startup_entries = v,
        (PropId::UninstallerFullFilename, PropValue::Str(v)) => {
            entry.set_uninstaller_full_filename(v.as_deref())
        }
        (PropId::UninstallerKind, PropValue::Kind(v)) => entry.uninstaller_kind = v,
        (PropId::UninstallerLocation, PropValue::Str(v)) => {
            entry.set_uninstaller_location(v.as_deref())
        }
        (PropId::UninstallString, PropValue::Str(v)) => entry.set_uninstall_string(v.as_deref()),
        (PropId::RawDisplayName, PropValue::Str(v)) => entry.set_raw_display_name(v.as_deref()),
        (PropId::IconBitmap, PropValue::Icon(v)) => entry.icon_bitmap = v,
        (PropId::SortedExecutables, PropValue::Sorted(v)) => entry.sorted_executables = v,
        _ => {}
    }
}

/// `Equals(value, property.Tag)` against a default entry. String defaults are
/// `null`, except `DisplayName` and `CustomNote` whose default getter yields
/// `string.Empty`.
pub fn is_default_value(id: PropId, value: &PropValue) -> bool {
    match (id, value) {
        (PropId::DisplayName | PropId::CustomNote, PropValue::Str(v)) => {
            v.as_deref().is_none_or(str::is_empty)
        }
        (_, PropValue::Str(v)) => v.is_none(),
        (_, PropValue::Guid(v)) => *v == guid_tools::EMPTY,
        (_, PropValue::FileSize(v)) => *v == FileSize::EMPTY,
        (_, PropValue::Date(v)) => *v == DateTimeValue::MIN_VALUE,
        (_, PropValue::Machine(v)) => *v == MachineType::Unknown,
        (_, PropValue::Kind(v)) => *v == UninstallerType::Unknown,
        (_, PropValue::Sorted(v)) => v.is_none(),
        (_, PropValue::Icon(v)) => v.is_none(),
        (_, PropValue::Startups(v)) => v.is_empty(),
    }
}

fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

fn string_new_is_longer(new_value: &PropValue, old_value: &PropValue) -> bool {
    match (new_value, old_value) {
        (PropValue::Str(Some(new_s)), PropValue::Str(Some(old_s))) => {
            utf16_len(new_s) > utf16_len(old_s)
        }
        _ => false,
    }
}

/// `CopyPropertyIfBetter(property, alwaysCopy)`.
pub fn copy_property_if_better(
    base: &mut ApplicationUninstallerEntry,
    merge: &ApplicationUninstallerEntry,
    id: PropId,
    always_copy: bool,
) {
    let new_value = get_prop(merge, id);
    if is_default_value(id, &new_value) {
        return;
    }
    if always_copy {
        set_prop(base, id, new_value);
        return;
    }
    let old_value = get_prop(base, id);
    if is_default_value(id, &old_value) || string_new_is_longer(&new_value, &old_value) {
        set_prop(base, id, new_value);
    }
}

/// Whether `id` currently holds its default value, without cloning strings,
/// vectors or `IconBitmap` the way `get_prop` must. Must stay equivalent to
/// `is_default_value(id, &get_prop(entry, id))`.
pub fn is_prop_default(entry: &ApplicationUninstallerEntry, id: PropId) -> bool {
    match id {
        PropId::DisplayName => {
            let raw_non_empty = entry
                .raw_display_name()
                .is_some_and(|raw| !raw.is_empty());
            let key_non_empty = entry
                .registry_key_name
                .as_deref()
                .is_some_and(|name| !name.is_empty());
            !raw_non_empty && !key_non_empty
        }
        PropId::AboutUrl => entry.about_url.is_none(),
        PropId::BundleProviderKey => entry.bundle_provider_key == guid_tools::EMPTY,
        PropId::Comment => entry.comment.is_none(),
        PropId::CustomNote => entry.custom_note().is_empty(),
        PropId::DisplayIcon => entry.display_icon().is_none(),
        PropId::DisplayVersion => entry.display_version.is_none(),
        PropId::EstimatedSize => entry.estimated_size == FileSize::EMPTY,
        PropId::InstallDate => entry.install_date == DateTimeValue::MIN_VALUE,
        PropId::InstallLocation => entry.install_location().is_none(),
        PropId::InstallSource => entry.install_source().is_none(),
        PropId::Is64Bit => entry.is64_bit == MachineType::Unknown,
        PropId::ModifyPath => entry.modify_path().is_none(),
        PropId::ParentKeyName => entry.parent_key_name.is_none(),
        PropId::Publisher => entry.publisher.is_none(),
        PropId::QuietUninstallString => entry.quiet_uninstall_string.is_none(),
        PropId::RatingId => entry.rating_id().is_none(),
        PropId::RegistryKeyName => entry.registry_key_name.is_none(),
        PropId::RegistryPath => entry.registry_path.is_none(),
        PropId::StartupEntries => entry.startup_entries.is_empty(),
        PropId::UninstallerFullFilename => entry.uninstaller_full_filename().is_none(),
        PropId::UninstallerKind => entry.uninstaller_kind == UninstallerType::Unknown,
        PropId::UninstallerLocation => entry.uninstaller_location().is_none(),
        PropId::UninstallString => entry.uninstall_string_opt().is_none(),
        PropId::RawDisplayName => entry.raw_display_name().is_none(),
        PropId::IconBitmap => entry.icon_bitmap.is_none(),
        PropId::SortedExecutables => entry.sorted_executables.is_none(),
    }
}

/// Test hook: whether a property currently holds its default value.
pub fn debug_is_default(entry: &ApplicationUninstallerEntry, id: PropId) -> bool {
    is_prop_default(entry, id)
}

/// Keep the config import used on all platforms (helpers referenced from
/// adders live in sibling modules; this constant documents the dependency).
pub const _CONFIG_ANCHOR: fn() -> &'static str = UninstallToolsGlobalConfig::assembly_location;
