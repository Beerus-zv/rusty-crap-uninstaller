//! Port of `Properties/Settings.settings` + `Program.PrepareSettings`.
//!
//! Every one of the 73 `Settings` properties is present with the same name,
//! C# default, and persistence format. Persistence goes through
//! `PortableSettingsProvider` exactly like the original (`RCU.settings`, migrated
//! from `BCUninstaller.settings` on first run),
//! and `apply_globals` mirrors the setting-to-`UninstallToolsGlobalConfig`
//! bindings made by `MainWindow` / `SettingsWindow`.

use std::path::{Path, PathBuf};

use app_model::config::UninstallToolsGlobalConfig;
use app_model::date_time::DateTimeValue;
use rcu_functions::application_list::ListSettings;
use portable_settings_provider::{
    PortableSettingsProvider, SettingsProperty, SettingsPropertyValue,
};

/// `Klocman.YesNoAsk`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum YesNoAsk {
    Ask,
    Yes,
    No,
}

impl YesNoAsk {
    pub fn as_csharp(self) -> &'static str {
        match self {
            YesNoAsk::Ask => "Ask",
            YesNoAsk::Yes => "Yes",
            YesNoAsk::No => "No",
        }
    }

    pub fn parse(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "yes" | "true" => YesNoAsk::Yes,
            "no" | "false" => YesNoAsk::No,
            _ => YesNoAsk::Ask,
        }
    }
}

/// `System.Windows.Forms.SortOrder`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortOrder {
    None,
    Ascending,
    Descending,
}

impl SortOrder {
    pub fn as_csharp(self) -> &'static str {
        match self {
            SortOrder::None => "None",
            SortOrder::Ascending => "Ascending",
            SortOrder::Descending => "Descending",
        }
    }

    pub fn parse(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "ascending" => SortOrder::Ascending,
            "descending" => SortOrder::Descending,
            _ => SortOrder::None,
        }
    }
}

/// `BulkCrapUninstaller.Forms.UninstallerListDoubleClickAction`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DoubleClickAction {
    OpenProperties,
    DoNothing,
    Uninstall,
}

impl DoubleClickAction {
    pub fn as_csharp(self) -> &'static str {
        match self {
            DoubleClickAction::OpenProperties => "OpenProperties",
            DoubleClickAction::DoNothing => "DoNothing",
            DoubleClickAction::Uninstall => "Uninstall",
        }
    }

    pub fn parse(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "donothing" => DoubleClickAction::DoNothing,
            "uninstall" => DoubleClickAction::Uninstall,
            _ => DoubleClickAction::OpenProperties,
        }
    }
}

/// GUI-only extension (`WindowTheme`, `"Dark"|"Light"|"System"`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowTheme {
    Dark,
    Light,
    System,
}

impl Default for WindowTheme {
    fn default() -> Self {
        WindowTheme::Dark
    }
}

impl WindowTheme {
    pub fn as_csharp(self) -> &'static str {
        match self {
            WindowTheme::Dark => "Dark",
            WindowTheme::Light => "Light",
            WindowTheme::System => "System",
        }
    }

    pub fn parse(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "light" => WindowTheme::Light,
            "system" => WindowTheme::System,
            _ => WindowTheme::Dark,
        }
    }
}

/// Number of columns in the application list (`Column::ALL`).
pub const COLUMN_COUNT: i32 = 21;

fn csharp_bool(value: bool) -> String {
    if value { "True" } else { "False" }.to_string()
}

fn parse_bool(value: &str, default: bool) -> bool {
    match value.trim().to_ascii_lowercase().as_str() {
        "true" => true,
        "false" => false,
        _ => default,
    }
}

fn parse_i32(value: &str, default: i32) -> i32 {
    value.trim().parse::<i32>().unwrap_or(default)
}

fn parse_u64(value: &str, default: u64) -> u64 {
    value.trim().parse::<u64>().unwrap_or(default)
}

/// C# `DateTime` round-trip format used by `Settings` XML (`1990-01-01T00:00:00`).
fn parse_datetime(value: &str, default: DateTimeValue) -> DateTimeValue {
    DateTimeValue::parse(value.trim()).unwrap_or(default)
}

fn format_datetime(value: DateTimeValue) -> String {
    // `DateTime.ToString(CultureInfo.InvariantCulture)` for a midnight date.
    let text = value.format_xml();
    // format_xml produces ISO-8601 with offset; the C# setting stores the
    // invariant round-trip form without offset for Unspecified midnight dates.
    match text.find('T') {
        Some(_) => text
            .trim_end_matches('Z')
            .split(['+', '-'])
            .next()
            .unwrap_or(&text)
            .to_string(),
        None => text,
    }
}

const DEFAULT_RATING_CACHE_DATE: &str = "1990-01-01T00:00:00";

fn default_rating_cache_date() -> DateTimeValue {
    DateTimeValue::parse(DEFAULT_RATING_CACHE_DATE)
        .unwrap_or_else(|| DateTimeValue::new(1990, 1, 1, 0, 0, 0))
}

/// All 73 C# `Settings` properties.
#[derive(Debug, Clone)]
pub struct Settings {
    pub uninstaller_list_use_checkboxes: bool,
    pub uninstaller_list_use_groups: bool,
    pub filter_hide_microsoft: bool,
    pub advanced_disable_protection: bool,
    pub misc_first_run: bool,
    pub advanced_intelligent_uninstaller_sorting: bool,
    pub uninstaller_list_view_state: String,
    pub toolbars_show_toolbar: bool,
    pub toolbars_show_settings: bool,
    pub filter_show_system_components: bool,
    pub window_use_system_theme: bool,
    pub filter_show_protected: bool,
    pub filter_show_updates: bool,
    pub messages_restore_points: YesNoAsk,
    pub advanced_simulate: bool,
    pub misc_version: String,
    pub debug: bool,
    pub messages_remove_junk: YesNoAsk,
    pub misc_check_for_updates: bool,
    pub backup_leftovers: YesNoAsk,
    pub messages_ask_remove_loud_items: bool,
    pub misc_feedback_nag_shown: bool,
    pub misc_send_statistics: bool,
    pub external_pre_commands: String,
    pub external_post_commands: String,
    pub toolbars_show_statusbar: bool,
    pub external_enable: bool,
    pub language: String,
    pub misc_user_id: u64,
    pub advanced_test_certificates: bool,
    pub advanced_test_invalid: bool,
    pub advanced_display_orphans: bool,
    pub uninstaller_list_sort_order: SortOrder,
    pub uninstaller_list_sort_column: i32,
    pub uninstaller_list_show_legend: bool,
    pub folders_custom_program_dirs: String,
    pub misc_auto_load_default_list: bool,
    pub misc_user_ratings: bool,
    pub misc_rating_cache_date: DateTimeValue,
    pub uninstall_prevent_shutdown: bool,
    pub uninstall_concurrency: bool,
    pub uninstall_concurrent_max_count: i32,
    pub uninstall_concurrent_one_loud: bool,
    pub uninstall_concurrent_disable_manual_collision_protection: bool,
    pub filter_show_store_apps: bool,
    pub quiet_retry_failed_once: bool,
    pub quiet_auto_kill_stuck: bool,
    pub quiet_automatization: bool,
    pub quiet_automatization_kill_stuck: bool,
    pub filter_show_win_features: bool,
    pub messages_show_all_bad_junk: bool,
    pub misc_feedback_nag_never_show: bool,
    pub scan_win_updates: bool,
    pub scan_win_features: bool,
    pub scan_steam: bool,
    pub scan_store_apps: bool,
    pub folders_auto_detect: bool,
    pub scan_drives: bool,
    pub scan_registry: bool,
    pub scan_pre_defined: bool,
    pub show_tree_map: bool,
    pub cache_certificates: bool,
    pub cache_app_info: bool,
    pub scan_chocolatey: bool,
    pub quiet_use_daemon: bool,
    pub scan_oculus: bool,
    pub advanced_highlight_special: bool,
    pub folders_scan_removable: bool,
    pub filter_show_tweaks: bool,
    pub misc_colorblind: bool,
    pub scan_scoop: bool,
    pub window_dpi_aware: bool,
    pub uninstaller_list_double_click_action: DoubleClickAction,
    pub window_theme: WindowTheme,
    pub uninstaller_list_hidden_columns: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            uninstaller_list_use_checkboxes: false,
            uninstaller_list_use_groups: true,
            filter_hide_microsoft: false,
            advanced_disable_protection: false,
            misc_first_run: true,
            advanced_intelligent_uninstaller_sorting: true,
            uninstaller_list_view_state: String::new(),
            toolbars_show_toolbar: true,
            toolbars_show_settings: true,
            filter_show_system_components: false,
            window_use_system_theme: false,
            filter_show_protected: false,
            filter_show_updates: false,
            messages_restore_points: YesNoAsk::Ask,
            advanced_simulate: false,
            misc_version: String::new(),
            debug: false,
            messages_remove_junk: YesNoAsk::Ask,
            misc_check_for_updates: false,
            backup_leftovers: YesNoAsk::Ask,
            messages_ask_remove_loud_items: true,
            misc_feedback_nag_shown: false,
            misc_send_statistics: false,
            external_pre_commands: String::new(),
            external_post_commands:
                "../BleachBit/bleachbit_console.exe --clean system.tmp system.logs system.memory_dump system.muicache system.prefetch system.recycle_bin"
                    .to_string(),
            toolbars_show_statusbar: true,
            external_enable: false,
            language: String::new(),
            misc_user_id: 0,
            advanced_test_certificates: true,
            advanced_test_invalid: true,
            advanced_display_orphans: true,
            uninstaller_list_sort_order: SortOrder::None,
            uninstaller_list_sort_column: 0,
            uninstaller_list_show_legend: true,
            folders_custom_program_dirs: String::new(),
            misc_auto_load_default_list: true,
            misc_user_ratings: false,
            misc_rating_cache_date: default_rating_cache_date(),
            uninstall_prevent_shutdown: true,
            uninstall_concurrency: true,
            uninstall_concurrent_max_count: 2,
            uninstall_concurrent_one_loud: true,
            uninstall_concurrent_disable_manual_collision_protection: false,
            filter_show_store_apps: true,
            quiet_retry_failed_once: true,
            quiet_auto_kill_stuck: true,
            quiet_automatization: true,
            quiet_automatization_kill_stuck: true,
            filter_show_win_features: false,
            messages_show_all_bad_junk: false,
            misc_feedback_nag_never_show: false,
            scan_win_updates: false,
            scan_win_features: false,
            scan_steam: true,
            scan_store_apps: true,
            folders_auto_detect: true,
            scan_drives: true,
            scan_registry: true,
            scan_pre_defined: true,
            show_tree_map: true,
            cache_certificates: true,
            cache_app_info: true,
            scan_chocolatey: true,
            quiet_use_daemon: true,
            scan_oculus: true,
            advanced_highlight_special: true,
            folders_scan_removable: false,
            filter_show_tweaks: true,
            misc_colorblind: false,
            scan_scoop: true,
            window_dpi_aware: true,
            uninstaller_list_double_click_action: DoubleClickAction::OpenProperties,
            window_theme: WindowTheme::Dark,
            uninstaller_list_hidden_columns: String::new(),
        }
    }
}

/// `SettingsManageability(Roaming)` is set on the settings declared in
/// `Settings.settings` with `Roaming=True`. Everything else is per-machine.
const ROAMING_SETTINGS: &[&str] = &[
    "UninstallerListUseCheckboxes",
    "UninstallerListUseGroups",
    "FilterHideMicrosoft",
    "AdvancedDisableProtection",
    "MiscFirstRun",
    "AdvancedIntelligentUninstallerSorting",
    "UninstallerListViewState",
    "ToolbarsShowToolbar",
    "ToolbarsShowSettings",
    "FilterShowSystemComponents",
    "WindowUseSystemTheme",
    "WindowTheme",
    "FilterShowProtected",
    "FilterShowUpdates",
    "MessagesRestorePoints",
    "AdvancedSimulate",
    "MiscVersion",
    "Debug",
];

fn is_roaming(name: &str) -> bool {
    ROAMING_SETTINGS.contains(&name)
}

impl Settings {
    fn property_definitions() -> Vec<SettingsProperty> {
        let d = Settings::default();
        let defs: [(&str, Option<String>, bool); 75] = [
            ("UninstallerListUseCheckboxes", Some(csharp_bool(d.uninstaller_list_use_checkboxes)), false),
            ("UninstallerListUseGroups", Some(csharp_bool(d.uninstaller_list_use_groups)), false),
            ("FilterHideMicrosoft", Some(csharp_bool(d.filter_hide_microsoft)), false),
            ("AdvancedDisableProtection", Some(csharp_bool(d.advanced_disable_protection)), false),
            ("MiscFirstRun", Some(csharp_bool(d.misc_first_run)), false),
            ("AdvancedIntelligentUninstallerSorting", Some(csharp_bool(d.advanced_intelligent_uninstaller_sorting)), false),
            ("UninstallerListViewState", Some(d.uninstaller_list_view_state.clone()), false),
            ("ToolbarsShowToolbar", Some(csharp_bool(d.toolbars_show_toolbar)), false),
            ("ToolbarsShowSettings", Some(csharp_bool(d.toolbars_show_settings)), false),
            ("FilterShowSystemComponents", Some(csharp_bool(d.filter_show_system_components)), false),
            ("WindowUseSystemTheme", Some(csharp_bool(d.window_use_system_theme)), false),
            ("FilterShowProtected", Some(csharp_bool(d.filter_show_protected)), false),
            ("FilterShowUpdates", Some(csharp_bool(d.filter_show_updates)), false),
            ("MessagesRestorePoints", Some(d.messages_restore_points.as_csharp().to_string()), false),
            ("AdvancedSimulate", Some(csharp_bool(d.advanced_simulate)), false),
            ("MiscVersion", Some(d.misc_version.clone()), false),
            ("Debug", Some(csharp_bool(d.debug)), false),
            ("MessagesRemoveJunk", Some(d.messages_remove_junk.as_csharp().to_string()), false),
            ("MiscCheckForUpdates", Some(csharp_bool(d.misc_check_for_updates)), false),
            ("BackupLeftovers", Some(d.backup_leftovers.as_csharp().to_string()), false),
            ("MessagesAskRemoveLoudItems", Some(csharp_bool(d.messages_ask_remove_loud_items)), false),
            ("MiscFeedbackNagShown", Some(csharp_bool(d.misc_feedback_nag_shown)), false),
            ("MiscSendStatistics", Some(csharp_bool(d.misc_send_statistics)), false),
            ("ExternalPreCommands", Some(d.external_pre_commands.clone()), false),
            ("ExternalPostCommands", Some(d.external_post_commands.clone()), false),
            ("ToolbarsShowStatusbar", Some(csharp_bool(d.toolbars_show_statusbar)), false),
            ("ExternalEnable", Some(csharp_bool(d.external_enable)), false),
            ("Language", Some(d.language.clone()), false),
            ("MiscUserId", Some(d.misc_user_id.to_string()), false),
            ("AdvancedTestCertificates", Some(csharp_bool(d.advanced_test_certificates)), false),
            ("AdvancedTestInvalid", Some(csharp_bool(d.advanced_test_invalid)), false),
            ("AdvancedDisplayOrphans", Some(csharp_bool(d.advanced_display_orphans)), false),
            ("UninstallerListSortOrder", Some(d.uninstaller_list_sort_order.as_csharp().to_string()), false),
            ("UninstallerListSortColumn", Some(d.uninstaller_list_sort_column.to_string()), false),
            ("UninstallerListShowLegend", Some(csharp_bool(d.uninstaller_list_show_legend)), false),
            ("FoldersCustomProgramDirs", Some(d.folders_custom_program_dirs.clone()), false),
            ("MiscAutoLoadDefaultList", Some(csharp_bool(d.misc_auto_load_default_list)), false),
            ("MiscUserRatings", Some(csharp_bool(d.misc_user_ratings)), false),
            ("MiscRatingCacheDate", Some(format_datetime(d.misc_rating_cache_date)), false),
            ("UninstallPreventShutdown", Some(csharp_bool(d.uninstall_prevent_shutdown)), false),
            ("UninstallConcurrency", Some(csharp_bool(d.uninstall_concurrency)), false),
            ("UninstallConcurrentMaxCount", Some(d.uninstall_concurrent_max_count.to_string()), false),
            ("UninstallConcurrentOneLoud", Some(csharp_bool(d.uninstall_concurrent_one_loud)), false),
            ("UninstallConcurrentDisableManualCollisionProtection", Some(csharp_bool(d.uninstall_concurrent_disable_manual_collision_protection)), false),
            ("FilterShowStoreApps", Some(csharp_bool(d.filter_show_store_apps)), false),
            ("QuietRetryFailedOnce", Some(csharp_bool(d.quiet_retry_failed_once)), false),
            ("QuietAutoKillStuck", Some(csharp_bool(d.quiet_auto_kill_stuck)), false),
            ("QuietAutomatization", Some(csharp_bool(d.quiet_automatization)), false),
            ("QuietAutomatizationKillStuck", Some(csharp_bool(d.quiet_automatization_kill_stuck)), false),
            ("FilterShowWinFeatures", Some(csharp_bool(d.filter_show_win_features)), false),
            ("MessagesShowAllBadJunk", Some(csharp_bool(d.messages_show_all_bad_junk)), false),
            ("MiscFeedbackNagNeverShow", Some(csharp_bool(d.misc_feedback_nag_never_show)), false),
            ("ScanWinUpdates", Some(csharp_bool(d.scan_win_updates)), false),
            ("ScanWinFeatures", Some(csharp_bool(d.scan_win_features)), false),
            ("ScanSteam", Some(csharp_bool(d.scan_steam)), false),
            ("ScanStoreApps", Some(csharp_bool(d.scan_store_apps)), false),
            ("FoldersAutoDetect", Some(csharp_bool(d.folders_auto_detect)), false),
            ("ScanDrives", Some(csharp_bool(d.scan_drives)), false),
            ("ScanRegistry", Some(csharp_bool(d.scan_registry)), false),
            ("ScanPreDefined", Some(csharp_bool(d.scan_pre_defined)), false),
            ("ShowTreeMap", Some(csharp_bool(d.show_tree_map)), false),
            ("CacheCertificates", Some(csharp_bool(d.cache_certificates)), false),
            ("CacheAppInfo", Some(csharp_bool(d.cache_app_info)), false),
            ("ScanChocolatey", Some(csharp_bool(d.scan_chocolatey)), false),
            ("QuietUseDaemon", Some(csharp_bool(d.quiet_use_daemon)), false),
            ("ScanOculus", Some(csharp_bool(d.scan_oculus)), false),
            ("AdvancedHighlightSpecial", Some(csharp_bool(d.advanced_highlight_special)), false),
            ("FoldersScanRemovable", Some(csharp_bool(d.folders_scan_removable)), false),
            ("FilterShowTweaks", Some(csharp_bool(d.filter_show_tweaks)), false),
            ("MiscColorblind", Some(csharp_bool(d.misc_colorblind)), false),
            ("ScanScoop", Some(csharp_bool(d.scan_scoop)), false),
            ("WindowDpiAware", Some(csharp_bool(d.window_dpi_aware)), false),
            ("UninstallerListDoubleClickAction", Some(d.uninstaller_list_double_click_action.as_csharp().to_string()), false),
            ("WindowTheme", Some(d.window_theme.as_csharp().to_string()), false),
            ("UninstallerListHiddenColumns", Some(String::new()), false),
        ];
        defs.into_iter()
            .map(|(name, default_value, _)| SettingsProperty {
                name: name.to_string(),
                default_value,
                is_roaming: is_roaming(name),
            })
            .collect()
    }

    /// `Settings.Default.Reload()` through `PortableSettingsProvider`.
    pub fn load() -> Self {
        let props = Self::property_definitions();
        let mut provider = PortableSettingsProvider::new();
        let values = provider.get_property_values(&props);
        let mut settings = Settings::default();
        let d = Settings::default();
        for value in values {
            let v = value.serialized_value.as_str();
            let n = value.property.name.as_str();
            match n {
                "UninstallerListUseCheckboxes" => settings.uninstaller_list_use_checkboxes = parse_bool(v, d.uninstaller_list_use_checkboxes),
                "UninstallerListUseGroups" => settings.uninstaller_list_use_groups = parse_bool(v, d.uninstaller_list_use_groups),
                "FilterHideMicrosoft" => settings.filter_hide_microsoft = parse_bool(v, d.filter_hide_microsoft),
                "AdvancedDisableProtection" => settings.advanced_disable_protection = parse_bool(v, d.advanced_disable_protection),
                "MiscFirstRun" => settings.misc_first_run = parse_bool(v, d.misc_first_run),
                "AdvancedIntelligentUninstallerSorting" => settings.advanced_intelligent_uninstaller_sorting = parse_bool(v, d.advanced_intelligent_uninstaller_sorting),
                "UninstallerListViewState" => settings.uninstaller_list_view_state = v.to_string(),
                "ToolbarsShowToolbar" => settings.toolbars_show_toolbar = parse_bool(v, d.toolbars_show_toolbar),
                "ToolbarsShowSettings" => settings.toolbars_show_settings = parse_bool(v, d.toolbars_show_settings),
                "FilterShowSystemComponents" => settings.filter_show_system_components = parse_bool(v, d.filter_show_system_components),
                "WindowUseSystemTheme" => settings.window_use_system_theme = parse_bool(v, d.window_use_system_theme),
                "FilterShowProtected" => settings.filter_show_protected = parse_bool(v, d.filter_show_protected),
                "FilterShowUpdates" => settings.filter_show_updates = parse_bool(v, d.filter_show_updates),
                "MessagesRestorePoints" => settings.messages_restore_points = YesNoAsk::parse(v),
                "AdvancedSimulate" => settings.advanced_simulate = parse_bool(v, d.advanced_simulate),
                "MiscVersion" => settings.misc_version = v.to_string(),
                "Debug" => settings.debug = parse_bool(v, d.debug),
                "MessagesRemoveJunk" => settings.messages_remove_junk = YesNoAsk::parse(v),
                "MiscCheckForUpdates" => settings.misc_check_for_updates = parse_bool(v, d.misc_check_for_updates),
                "BackupLeftovers" => settings.backup_leftovers = YesNoAsk::parse(v),
                "MessagesAskRemoveLoudItems" => settings.messages_ask_remove_loud_items = parse_bool(v, d.messages_ask_remove_loud_items),
                "MiscFeedbackNagShown" => settings.misc_feedback_nag_shown = parse_bool(v, d.misc_feedback_nag_shown),
                "MiscSendStatistics" => settings.misc_send_statistics = parse_bool(v, d.misc_send_statistics),
                "ExternalPreCommands" => settings.external_pre_commands = v.to_string(),
                "ExternalPostCommands" => settings.external_post_commands = v.to_string(),
                "ToolbarsShowStatusbar" => settings.toolbars_show_statusbar = parse_bool(v, d.toolbars_show_statusbar),
                "ExternalEnable" => settings.external_enable = parse_bool(v, d.external_enable),
                "Language" => settings.language = v.to_string(),
                "MiscUserId" => settings.misc_user_id = parse_u64(v, d.misc_user_id),
                "AdvancedTestCertificates" => settings.advanced_test_certificates = parse_bool(v, d.advanced_test_certificates),
                "AdvancedTestInvalid" => settings.advanced_test_invalid = parse_bool(v, d.advanced_test_invalid),
                "AdvancedDisplayOrphans" => settings.advanced_display_orphans = parse_bool(v, d.advanced_display_orphans),
                "UninstallerListSortOrder" => settings.uninstaller_list_sort_order = SortOrder::parse(v),
                "UninstallerListSortColumn" => settings.uninstaller_list_sort_column = parse_i32(v, d.uninstaller_list_sort_column),
                "UninstallerListShowLegend" => settings.uninstaller_list_show_legend = parse_bool(v, d.uninstaller_list_show_legend),
                "FoldersCustomProgramDirs" => settings.folders_custom_program_dirs = v.to_string(),
                "MiscAutoLoadDefaultList" => settings.misc_auto_load_default_list = parse_bool(v, d.misc_auto_load_default_list),
                "MiscUserRatings" => settings.misc_user_ratings = parse_bool(v, d.misc_user_ratings),
                "MiscRatingCacheDate" => settings.misc_rating_cache_date = parse_datetime(v, d.misc_rating_cache_date),
                "UninstallPreventShutdown" => settings.uninstall_prevent_shutdown = parse_bool(v, d.uninstall_prevent_shutdown),
                "UninstallConcurrency" => settings.uninstall_concurrency = parse_bool(v, d.uninstall_concurrency),
                "UninstallConcurrentMaxCount" => settings.uninstall_concurrent_max_count = parse_i32(v, d.uninstall_concurrent_max_count),
                "UninstallConcurrentOneLoud" => settings.uninstall_concurrent_one_loud = parse_bool(v, d.uninstall_concurrent_one_loud),
                "UninstallConcurrentDisableManualCollisionProtection" => settings.uninstall_concurrent_disable_manual_collision_protection = parse_bool(v, d.uninstall_concurrent_disable_manual_collision_protection),
                "FilterShowStoreApps" => settings.filter_show_store_apps = parse_bool(v, d.filter_show_store_apps),
                "QuietRetryFailedOnce" => settings.quiet_retry_failed_once = parse_bool(v, d.quiet_retry_failed_once),
                "QuietAutoKillStuck" => settings.quiet_auto_kill_stuck = parse_bool(v, d.quiet_auto_kill_stuck),
                "QuietAutomatization" => settings.quiet_automatization = parse_bool(v, d.quiet_automatization),
                "QuietAutomatizationKillStuck" => settings.quiet_automatization_kill_stuck = parse_bool(v, d.quiet_automatization_kill_stuck),
                "FilterShowWinFeatures" => settings.filter_show_win_features = parse_bool(v, d.filter_show_win_features),
                "MessagesShowAllBadJunk" => settings.messages_show_all_bad_junk = parse_bool(v, d.messages_show_all_bad_junk),
                "MiscFeedbackNagNeverShow" => settings.misc_feedback_nag_never_show = parse_bool(v, d.misc_feedback_nag_never_show),
                "ScanWinUpdates" => settings.scan_win_updates = parse_bool(v, d.scan_win_updates),
                "ScanWinFeatures" => settings.scan_win_features = parse_bool(v, d.scan_win_features),
                "ScanSteam" => settings.scan_steam = parse_bool(v, d.scan_steam),
                "ScanStoreApps" => settings.scan_store_apps = parse_bool(v, d.scan_store_apps),
                "FoldersAutoDetect" => settings.folders_auto_detect = parse_bool(v, d.folders_auto_detect),
                "ScanDrives" => settings.scan_drives = parse_bool(v, d.scan_drives),
                "ScanRegistry" => settings.scan_registry = parse_bool(v, d.scan_registry),
                "ScanPreDefined" => settings.scan_pre_defined = parse_bool(v, d.scan_pre_defined),
                "ShowTreeMap" => settings.show_tree_map = parse_bool(v, d.show_tree_map),
                "CacheCertificates" => settings.cache_certificates = parse_bool(v, d.cache_certificates),
                "CacheAppInfo" => settings.cache_app_info = parse_bool(v, d.cache_app_info),
                "ScanChocolatey" => settings.scan_chocolatey = parse_bool(v, d.scan_chocolatey),
                "QuietUseDaemon" => settings.quiet_use_daemon = parse_bool(v, d.quiet_use_daemon),
                "ScanOculus" => settings.scan_oculus = parse_bool(v, d.scan_oculus),
                "AdvancedHighlightSpecial" => settings.advanced_highlight_special = parse_bool(v, d.advanced_highlight_special),
                "FoldersScanRemovable" => settings.folders_scan_removable = parse_bool(v, d.folders_scan_removable),
                "FilterShowTweaks" => settings.filter_show_tweaks = parse_bool(v, d.filter_show_tweaks),
                "MiscColorblind" => settings.misc_colorblind = parse_bool(v, d.misc_colorblind),
                "ScanScoop" => settings.scan_scoop = parse_bool(v, d.scan_scoop),
                "WindowDpiAware" => settings.window_dpi_aware = parse_bool(v, d.window_dpi_aware),
                "UninstallerListDoubleClickAction" => settings.uninstaller_list_double_click_action = DoubleClickAction::parse(v),
                "WindowTheme" => settings.window_theme = WindowTheme::parse(v),
                "UninstallerListHiddenColumns" => settings.uninstaller_list_hidden_columns = v.to_string(),
                _ => {}
            }
        }
        // Legacy setting: WindowUseSystemTheme=true means follow the OS theme.
        if settings.window_use_system_theme {
            settings.window_theme = WindowTheme::System;
        } else if settings.window_theme == WindowTheme::System {
            settings.window_theme = WindowTheme::Dark;
        }
        settings
    }

    fn serialize_values(&self) -> Vec<SettingsPropertyValue> {
        let values: Vec<(&str, String)> = vec![
            ("UninstallerListUseCheckboxes", csharp_bool(self.uninstaller_list_use_checkboxes)),
            ("UninstallerListUseGroups", csharp_bool(self.uninstaller_list_use_groups)),
            ("FilterHideMicrosoft", csharp_bool(self.filter_hide_microsoft)),
            ("AdvancedDisableProtection", csharp_bool(self.advanced_disable_protection)),
            ("MiscFirstRun", csharp_bool(self.misc_first_run)),
            ("AdvancedIntelligentUninstallerSorting", csharp_bool(self.advanced_intelligent_uninstaller_sorting)),
            ("UninstallerListViewState", self.uninstaller_list_view_state.clone()),
            ("ToolbarsShowToolbar", csharp_bool(self.toolbars_show_toolbar)),
            ("ToolbarsShowSettings", csharp_bool(self.toolbars_show_settings)),
            ("FilterShowSystemComponents", csharp_bool(self.filter_show_system_components)),
            ("WindowUseSystemTheme", csharp_bool(self.window_theme == WindowTheme::System)),
            ("FilterShowProtected", csharp_bool(self.filter_show_protected)),
            ("FilterShowUpdates", csharp_bool(self.filter_show_updates)),
            ("MessagesRestorePoints", self.messages_restore_points.as_csharp().to_string()),
            ("AdvancedSimulate", csharp_bool(self.advanced_simulate)),
            ("MiscVersion", self.misc_version.clone()),
            ("Debug", csharp_bool(self.debug)),
            ("MessagesRemoveJunk", self.messages_remove_junk.as_csharp().to_string()),
            ("MiscCheckForUpdates", csharp_bool(self.misc_check_for_updates)),
            ("BackupLeftovers", self.backup_leftovers.as_csharp().to_string()),
            ("MessagesAskRemoveLoudItems", csharp_bool(self.messages_ask_remove_loud_items)),
            ("MiscFeedbackNagShown", csharp_bool(self.misc_feedback_nag_shown)),
            ("MiscSendStatistics", csharp_bool(self.misc_send_statistics)),
            ("ExternalPreCommands", self.external_pre_commands.clone()),
            ("ExternalPostCommands", self.external_post_commands.clone()),
            ("ToolbarsShowStatusbar", csharp_bool(self.toolbars_show_statusbar)),
            ("ExternalEnable", csharp_bool(self.external_enable)),
            ("Language", self.language.clone()),
            ("MiscUserId", self.misc_user_id.to_string()),
            ("AdvancedTestCertificates", csharp_bool(self.advanced_test_certificates)),
            ("AdvancedTestInvalid", csharp_bool(self.advanced_test_invalid)),
            ("AdvancedDisplayOrphans", csharp_bool(self.advanced_display_orphans)),
            ("UninstallerListSortOrder", self.uninstaller_list_sort_order.as_csharp().to_string()),
            ("UninstallerListSortColumn", self.uninstaller_list_sort_column.to_string()),
            ("UninstallerListShowLegend", csharp_bool(self.uninstaller_list_show_legend)),
            ("FoldersCustomProgramDirs", self.folders_custom_program_dirs.clone()),
            ("MiscAutoLoadDefaultList", csharp_bool(self.misc_auto_load_default_list)),
            ("MiscUserRatings", csharp_bool(self.misc_user_ratings)),
            ("MiscRatingCacheDate", format_datetime(self.misc_rating_cache_date)),
            ("UninstallPreventShutdown", csharp_bool(self.uninstall_prevent_shutdown)),
            ("UninstallConcurrency", csharp_bool(self.uninstall_concurrency)),
            ("UninstallConcurrentMaxCount", self.uninstall_concurrent_max_count.to_string()),
            ("UninstallConcurrentOneLoud", csharp_bool(self.uninstall_concurrent_one_loud)),
            ("UninstallConcurrentDisableManualCollisionProtection", csharp_bool(self.uninstall_concurrent_disable_manual_collision_protection)),
            ("FilterShowStoreApps", csharp_bool(self.filter_show_store_apps)),
            ("QuietRetryFailedOnce", csharp_bool(self.quiet_retry_failed_once)),
            ("QuietAutoKillStuck", csharp_bool(self.quiet_auto_kill_stuck)),
            ("QuietAutomatization", csharp_bool(self.quiet_automatization)),
            ("QuietAutomatizationKillStuck", csharp_bool(self.quiet_automatization_kill_stuck)),
            ("FilterShowWinFeatures", csharp_bool(self.filter_show_win_features)),
            ("MessagesShowAllBadJunk", csharp_bool(self.messages_show_all_bad_junk)),
            ("MiscFeedbackNagNeverShow", csharp_bool(self.misc_feedback_nag_never_show)),
            ("ScanWinUpdates", csharp_bool(self.scan_win_updates)),
            ("ScanWinFeatures", csharp_bool(self.scan_win_features)),
            ("ScanSteam", csharp_bool(self.scan_steam)),
            ("ScanStoreApps", csharp_bool(self.scan_store_apps)),
            ("FoldersAutoDetect", csharp_bool(self.folders_auto_detect)),
            ("ScanDrives", csharp_bool(self.scan_drives)),
            ("ScanRegistry", csharp_bool(self.scan_registry)),
            ("ScanPreDefined", csharp_bool(self.scan_pre_defined)),
            ("ShowTreeMap", csharp_bool(self.show_tree_map)),
            ("CacheCertificates", csharp_bool(self.cache_certificates)),
            ("CacheAppInfo", csharp_bool(self.cache_app_info)),
            ("ScanChocolatey", csharp_bool(self.scan_chocolatey)),
            ("QuietUseDaemon", csharp_bool(self.quiet_use_daemon)),
            ("ScanOculus", csharp_bool(self.scan_oculus)),
            ("AdvancedHighlightSpecial", csharp_bool(self.advanced_highlight_special)),
            ("FoldersScanRemovable", csharp_bool(self.folders_scan_removable)),
            ("FilterShowTweaks", csharp_bool(self.filter_show_tweaks)),
            ("MiscColorblind", csharp_bool(self.misc_colorblind)),
            ("ScanScoop", csharp_bool(self.scan_scoop)),
            ("WindowDpiAware", csharp_bool(self.window_dpi_aware)),
            ("UninstallerListDoubleClickAction", self.uninstaller_list_double_click_action.as_csharp().to_string()),
            ("WindowTheme", self.window_theme.as_csharp().to_string()),
            ("UninstallerListHiddenColumns", self.uninstaller_list_hidden_columns.clone()),
        ];
        values
            .into_iter()
            .map(|(name, serialized_value)| SettingsPropertyValue {
                property: SettingsProperty {
                    name: name.to_string(),
                    default_value: None,
                    is_roaming: is_roaming(name),
                },
                serialized_value,
            })
            .collect()
    }

    /// `Settings.Default.Save()`.
    pub fn save(&self) {
        let values = self.serialize_values();
        let mut provider = PortableSettingsProvider::new();
        provider.set_property_values(&values);
    }

    /// Indices of the application-list columns hidden by the user.
    pub fn hidden_columns(&self) -> Vec<i32> {
        let mut cols: Vec<i32> = self
            .uninstaller_list_hidden_columns
            .split(',')
            .filter_map(|s| s.trim().parse::<i32>().ok())
            .filter(|i| (0..COLUMN_COUNT).contains(i))
            .collect();
        cols.sort_unstable();
        cols.dedup();
        cols
    }

    pub fn set_column_hidden(&mut self, index: i32, hidden: bool) {
        if !(0..COLUMN_COUNT).contains(&index) {
            return;
        }
        let mut cols = self.hidden_columns();
        if hidden {
            if !cols.contains(&index) {
                cols.push(index);
            }
        } else {
            cols.retain(|&i| i != index);
        }
        cols.sort_unstable();
        self.uninstaller_list_hidden_columns = cols
            .iter()
            .map(|i| i.to_string())
            .collect::<Vec<_>>()
            .join(",");
    }

    /// Map to `rcu_functions::application_list::ListSettings`.
    pub fn list_settings(&self) -> ListSettings {
        ListSettings {
            advanced_test_certificates: self.advanced_test_certificates,
            advanced_highlight_special: self.advanced_highlight_special,
            advanced_test_invalid: self.advanced_test_invalid,
            advanced_display_orphans: self.advanced_display_orphans,
            filter_hide_microsoft: self.filter_hide_microsoft,
            filter_show_store_apps: self.filter_show_store_apps,
            filter_show_win_features: self.filter_show_win_features,
            filter_show_protected: self.filter_show_protected,
            filter_show_system_components: self.filter_show_system_components,
            filter_show_updates: self.filter_show_updates,
            filter_show_tweaks: self.filter_show_tweaks,
            misc_colorblind: self.misc_colorblind,
        }
    }

    /// Push settings into the engine global configuration.
    pub fn apply_globals(&self) {
        UninstallToolsGlobalConfig::set_scan_registry(self.scan_registry);
        UninstallToolsGlobalConfig::set_scan_drives(self.scan_drives);
        UninstallToolsGlobalConfig::set_scan_pre_defined(self.scan_pre_defined);
        UninstallToolsGlobalConfig::set_scan_steam(self.scan_steam);
        UninstallToolsGlobalConfig::set_scan_store_apps(self.scan_store_apps);
        UninstallToolsGlobalConfig::set_scan_oculus(self.scan_oculus);
        UninstallToolsGlobalConfig::set_scan_win_features(self.scan_win_features);
        UninstallToolsGlobalConfig::set_scan_win_updates(self.scan_win_updates);
        UninstallToolsGlobalConfig::set_scan_chocolatey(self.scan_chocolatey);
        UninstallToolsGlobalConfig::set_scan_scoop(self.scan_scoop);
        UninstallToolsGlobalConfig::set_enable_app_info_cache(self.cache_app_info);
        UninstallToolsGlobalConfig::set_quiet_automatization(self.quiet_automatization);
        UninstallToolsGlobalConfig::set_quiet_automatization_kill_stuck(
            self.quiet_automatization_kill_stuck,
        );
        UninstallToolsGlobalConfig::set_use_quiet_uninstall_daemon(self.quiet_use_daemon);
        UninstallToolsGlobalConfig::set_auto_detect_custom_program_files(self.folders_auto_detect);
        UninstallToolsGlobalConfig::set_auto_detect_scan_removable(self.folders_scan_removable);
        let custom: Vec<String> = self
            .folders_custom_program_dirs
            .split([';', '\n', '\r'])
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect();
        UninstallToolsGlobalConfig::set_custom_program_files(if custom.is_empty() {
            None
        } else {
            Some(custom)
        });
    }
}

/// Settings file stem for the Rust port (`RCU.settings`).
const EXE_NAME: &str = "RCU";
/// Settings file stem of the original BCUninstaller installation.
const LEGACY_EXE_NAME: &str = "BCUninstaller";

/// Copies `BCUninstaller.settings` to `RCU.settings` on the first run after
/// the rename. An existing `RCU.settings` always wins; the legacy file is left
/// untouched as a fallback.
pub fn migrate_legacy_settings(dir: &Path) -> Option<PathBuf> {
    let target = dir.join(format!("{EXE_NAME}.settings"));
    if target.exists() {
        return None;
    }
    let legacy = dir.join(format!("{LEGACY_EXE_NAME}.settings"));
    if !legacy.is_file() {
        return None;
    }
    std::fs::copy(&legacy, &target).ok()?;
    Some(target)
}

/// `Program.PrepareSettings`: path overrides, validation and one-time
/// migration of the settings file. Returns `(settings, is_after_upgrade)`.
pub fn prepare_settings(assembly_location: &Path) -> (Settings, bool) {
    // Bundled launcher: win-*/RCU.exe shares the launcher's settings.
    let mut dir: PathBuf = assembly_location.to_path_buf();
    if dir
        .file_name()
        .and_then(|n| n.to_str())
        .map(|n| n.starts_with("win-"))
        .unwrap_or(false)
    {
        if let Some(parent) = dir.parent() {
            if parent.join(format!("{EXE_NAME}.exe")).exists() {
                dir = parent.to_path_buf();
            }
        }
    }

    migrate_legacy_settings(&dir);
    let config_file = dir.join(format!("{EXE_NAME}.settings"));
    portable_settings_provider::set_app_settings_path_override(Some(dir.to_string_lossy().into_owned()));
    portable_settings_provider::set_application_name_override(Some(EXE_NAME.to_string()));

    let mut after_upgrade = false;
    let mut valid = false;
    let mut doc = portable_settings_provider::xml::XmlDocument::new();
    if doc.load_into(&config_file).is_ok() {
        if let Some(root) = doc.document_element() {
            if root.child("MiscVersion").is_some() {
                valid = true;
            }
        }
    }
    if !valid {
        // Missing or malformed settings file: start from defaults and rewrite.
        let _ = std::fs::remove_file(&config_file);
    }

    let mut settings = Settings::load();

    // Ensure the user id is valid: StableHash of the current Windows identity.
    if settings.misc_user_id == 0 {
        let sid = kloc_tools::tools::windows_tools::get_user_sid_string().unwrap_or_default();
        let user = std::env::var("USERNAME").unwrap_or_default();
        let domain = std::env::var("USERDOMAIN").unwrap_or_default();
        let identity = format!("{sid}{domain}{user}");
        settings.misc_user_id = rcu_functions::ratings::stable_hash(Some(identity.as_str()));
    }

    // Version migration: clear caches once after an upgrade.
    if !settings.misc_version.is_empty() {
        let current = rcu_functions::tools::update_grabber::ASSEMBLY_VERSION;
        if let Some(parsed) = kloc_tools::tools::windows_tools::parse_version(&settings.misc_version) {
            if rcu_functions::tools::update_grabber::version_cmp(parsed, current)
                == std::cmp::Ordering::Less
            {
                after_upgrade = true;
            }
        }
    }
    settings.misc_version = rcu_functions::tools::update_grabber::version_to_string(
        rcu_functions::tools::update_grabber::ASSEMBLY_VERSION,
    );

    settings.apply_globals();
    (settings, after_upgrade)
}

/// Serializes tests that redirect the process-wide settings path override.
#[cfg(test)]
pub(crate) static TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_csharp_settings() {
        let s = Settings::default();
        assert!(!s.uninstaller_list_use_checkboxes);
        assert!(s.uninstaller_list_use_groups);
        assert_eq!(s.messages_remove_junk, YesNoAsk::Ask);
        assert_eq!(s.uninstaller_list_double_click_action, DoubleClickAction::OpenProperties);
        assert_eq!(s.uninstaller_list_sort_order, SortOrder::None);
        assert_eq!(s.uninstaller_list_sort_column, 0);
        assert_eq!(s.misc_user_id, 0);
        assert!(s.quiet_use_daemon);
        assert_eq!(s.window_theme, WindowTheme::Dark);
        assert!(s.uninstaller_list_hidden_columns.is_empty());
    }

    #[test]
    fn property_definitions_cover_all_settings() {
        assert_eq!(Settings::property_definitions().len(), 75);
        assert_eq!(Settings::default().serialize_values().len(), 75);
    }

    #[test]
    fn window_theme_round_trip() {
        for v in [WindowTheme::Dark, WindowTheme::Light, WindowTheme::System] {
            assert_eq!(WindowTheme::parse(v.as_csharp()), v);
        }
        assert_eq!(WindowTheme::default(), WindowTheme::Dark);
        assert_eq!(WindowTheme::parse("bogus"), WindowTheme::Dark);
    }

    #[test]
    fn hidden_columns_set_round_trip() {
        let mut s = Settings::default();
        assert!(s.hidden_columns().is_empty());
        s.set_column_hidden(3, true);
        s.set_column_hidden(7, true);
        assert_eq!(s.hidden_columns(), vec![3, 7]);
        s.set_column_hidden(3, false);
        assert_eq!(s.hidden_columns(), vec![7]);
        s.set_column_hidden(99, true); // out of range ignored
        s.set_column_hidden(-1, true);
        assert_eq!(s.hidden_columns(), vec![7]);
    }

    #[test]
    fn first_run_flag_persists_across_reload() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!(
            "bcu-first-run-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        portable_settings_provider::set_app_settings_path_override(Some(
            dir.to_string_lossy().into_owned(),
        ));
        portable_settings_provider::set_application_name_override(Some(
            "bcu_first_run_test".to_string(),
        ));

        let mut s = Settings::default();
        assert!(s.misc_first_run);
        s.misc_first_run = false;
        s.save();

        let reloaded = Settings::load();
        assert!(!reloaded.misc_first_run);

        portable_settings_provider::set_application_name_override(None);
        portable_settings_provider::set_app_settings_path_override(None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn legacy_bcuninstaller_settings_migrate_to_rcu() {
        let dir = std::env::temp_dir().join(format!(
            "rcu-legacy-settings-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        std::fs::write(dir.join("BCUninstaller.settings"), b"<Settings><MiscVersion>6.3.0</MiscVersion></Settings>").unwrap();
        let migrated = migrate_legacy_settings(&dir);
        assert_eq!(migrated, Some(dir.join("RCU.settings")));
        assert_eq!(
            std::fs::read(dir.join("RCU.settings")).unwrap(),
            b"<Settings><MiscVersion>6.3.0</MiscVersion></Settings>"
        );
        assert!(dir.join("BCUninstaller.settings").exists());

        // An existing RCU.settings is never overwritten by the legacy copy.
        std::fs::write(dir.join("RCU.settings"), b"<Settings><MiscVersion>9.9.9</MiscVersion></Settings>").unwrap();
        assert_eq!(migrate_legacy_settings(&dir), None);
        assert_eq!(
            std::fs::read(dir.join("RCU.settings")).unwrap(),
            b"<Settings><MiscVersion>9.9.9</MiscVersion></Settings>"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn yes_no_ask_round_trip() {
        for v in [YesNoAsk::Ask, YesNoAsk::Yes, YesNoAsk::No] {
            assert_eq!(YesNoAsk::parse(v.as_csharp()), v);
        }
        for v in [SortOrder::None, SortOrder::Ascending, SortOrder::Descending] {
            assert_eq!(SortOrder::parse(v.as_csharp()), v);
        }
        for v in [
            DoubleClickAction::OpenProperties,
            DoubleClickAction::DoNothing,
            DoubleClickAction::Uninstall,
        ] {
            assert_eq!(DoubleClickAction::parse(v.as_csharp()), v);
        }
    }
}
