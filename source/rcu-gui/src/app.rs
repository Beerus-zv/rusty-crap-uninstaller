//! Application state, worker orchestration and eframe entry point for the
//! egui port of `MainWindow` / `AppUninstaller`.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};

use app_model::entry::ApplicationUninstallerEntry;
use app_model::lists::{
    ComparisonMethod, FilterCondition, UninstallList,
};
use app_model::progress::{ListGenerationCallback, ListGenerationProgress};
use app_model::startup::StartupEntryBase;
use rcu_functions::application_list::{
    self, ApplicationListColors, FilteringState, ListSettings,
};
use rcu_functions::properties::InfoType;
use rcu_functions::ratings::{RatingManagerWrapper, UninstallerRating};
use rcu_functions::tools::update_grabber;
use eframe::egui;
use engine::factory::application_uninstaller_factory as factory;
use app_model::junk::containers::IJunkResult;
use engine::uninstaller;
use engine::uninstaller::bulk_entry::BulkUninstallEntry;
use engine::uninstaller::BulkUninstallConfiguration;
use kloc_tools::io::file_size::FileSize;

use crate::i18n::{tr, tr_args};
use crate::settings::{DoubleClickAction, Settings, SortOrder, YesNoAsk};
use crate::shell;

// ---------------------------------------------------------------------------
// Columns
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Column {
    Name,
    CustomNote,
    Publisher,
    Certificate,
    UserRating,
    Version,
    InstallDate,
    Size,
    Startup,
    Bit64,
    UninstallString,
    AboutUrl,
    InstallSource,
    InstallLocation,
    UninstallerKind,
    SystemComponent,
    Protected,
    Integrity,
    RegistryKey,
    ProductCode,
    QuietUninstallString,
}

impl Column {
    pub const ALL: [Column; 21] = [
        Column::Name,
        Column::CustomNote,
        Column::Publisher,
        Column::Certificate,
        Column::UserRating,
        Column::Version,
        Column::InstallDate,
        Column::Size,
        Column::Startup,
        Column::Bit64,
        Column::UninstallString,
        Column::AboutUrl,
        Column::InstallSource,
        Column::InstallLocation,
        Column::UninstallerKind,
        Column::SystemComponent,
        Column::Protected,
        Column::Integrity,
        Column::RegistryKey,
        Column::ProductCode,
        Column::QuietUninstallString,
    ];

    pub fn index(self) -> usize {
        Column::ALL.iter().position(|c| *c == self).unwrap_or(0)
    }

    pub fn from_index(index: usize) -> Column {
        Column::ALL.get(index).copied().unwrap_or(Column::Name)
    }

    pub fn title(self) -> String {
        let en = match self {
            Column::Name => "Name",
            Column::CustomNote => "Custom Note",
            Column::Publisher => "Publisher",
            Column::Certificate => "Certificate",
            Column::UserRating => "User rating",
            Column::Version => "Version",
            Column::InstallDate => "Install Date",
            Column::Size => "Size",
            Column::Startup => "Startup",
            Column::Bit64 => "64bit",
            Column::UninstallString => "Uninstall command",
            Column::AboutUrl => "About URL",
            Column::InstallSource => "Install Source",
            Column::InstallLocation => "Install Location",
            Column::UninstallerKind => "Uninstaller Kind",
            Column::SystemComponent => "System Component",
            Column::Protected => "Protected",
            Column::Integrity => "Integrity",
            Column::RegistryKey => "Registry key",
            Column::ProductCode => "Product code",
            Column::QuietUninstallString => "Quiet uninstall command",
        };
        crate::i18n::tr(en)
    }

    pub fn width(self) -> f32 {
        match self {
            Column::Name => 240.0,
            Column::CustomNote => 130.0,
            Column::Publisher => 150.0,
            Column::Certificate => 90.0,
            Column::UserRating => 120.0,
            Column::Version => 80.0,
            Column::InstallDate => 90.0,
            Column::Size => 75.0,
            Column::Startup => 60.0,
            Column::Bit64 => 70.0,
            Column::UninstallString => 230.0,
            Column::AboutUrl => 170.0,
            Column::InstallSource => 170.0,
            Column::InstallLocation => 230.0,
            Column::UninstallerKind => 110.0,
            Column::SystemComponent => 70.0,
            Column::Protected => 65.0,
            Column::Integrity => 100.0,
            Column::RegistryKey => 230.0,
            Column::ProductCode => 140.0,
            Column::QuietUninstallString => 230.0,
        }
    }
}

// ---------------------------------------------------------------------------
// Basic UI state types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MainTab {
    Apps,
    Treemap,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RowItem {
    Group(String),
    Entry(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuickFilter {
    Everything,
    Basic,
    Advanced,
    SystemComponents,
    AutomaticallyStarted,
    WebBrowsers,
    Tweaks,
    Updates,
    Protected,
    Invalid,
    Orphans,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnlineService {
    Google,
    FileHippo,
    SourceForge,
    FossHub,
    AlternativeTo,
    GitHub,
    SlantCo,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathPurpose {
    OpenList,
    SaveList,
    ExportXml,
    ExportJson,
    BackupRegistry,
    JunkBackupFolder,
    ScanDirectory,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextPromptKind {
    Rename,
    Note,
}

#[derive(Debug, Clone)]
pub struct TextPrompt {
    pub id: u64,
    pub title: String,
    pub text: String,
    pub kind: TextPromptKind,
}

#[derive(Debug, Clone)]
pub struct PathPrompt {
    pub title: String,
    pub hint: String,
    pub text: String,
    pub purpose: PathPurpose,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfirmAction {
    Uninstall { ids: Vec<u64>, quiet: bool, safe_mode: bool },
    DeleteJunk { all: bool, backup: bool },
    DeleteStartups { indices: Vec<usize> },
    ClearRatings,
    DeleteRegistryKeys { ids: Vec<u64> },
    DeleteFolders { ids: Vec<u64> },
}

#[derive(Debug, Clone)]
pub struct ConfirmBox {
    pub title: String,
    pub text: String,
    pub yes_text: String,
    pub action: ConfirmAction,
}

#[derive(Debug, Clone)]
pub struct MessageBox {
    pub title: String,
    pub text: String,
}

/// `MessageBoxes.LookForJunkQuestion` prompt state.
#[derive(Debug, Clone)]
pub struct JunkPrompt {
    pub remember: bool,
}

/// Post-uninstall continuation: targets for `SearchForAndRemoveJunk`, kept
/// until the leftover window closes and external post commands run.
#[derive(Debug, Clone)]
pub struct PostUninstallFlow {
    pub targets: Vec<ApplicationUninstallerEntry>,
}

#[derive(Debug, Clone)]
pub struct PropertiesDialog {
    pub id: u64,
    pub entry_name: String,
    pub tab: InfoType,
    pub rows: Vec<(String, String)>,
    pub loaded_tab: Option<InfoType>,
}

pub struct Dialogs {
    pub settings: bool,
    pub settings_backup: Option<Settings>,
    pub properties: Option<PropertiesDialog>,
    pub about: bool,
    pub legend: bool,
    pub first_start: bool,
    pub news: bool,
    pub clipboard: bool,
    pub clipboard_choice: usize,
    pub rename: Option<TextPrompt>,
    pub note: Option<TextPrompt>,
    pub rating: bool,
    pub rating_choice: i32,
    pub path_prompt: Option<PathPrompt>,
    pub confirm: Option<ConfirmBox>,
    pub message: Option<MessageBox>,
    pub junk_prompt: Option<JunkPrompt>,
}

impl Default for Dialogs {
    fn default() -> Self {
        Self {
            settings: false,
            settings_backup: None,
            properties: None,
            about: false,
            legend: false,
            first_start: false,
            news: false,
            clipboard: false,
            clipboard_choice: 0,
            rename: None,
            note: None,
            rating: false,
            rating_choice: 0,
            path_prompt: None,
            confirm: None,
            message: None,
            junk_prompt: None,
        }
    }
}

// ---------------------------------------------------------------------------
// Worker messages and job state
// ---------------------------------------------------------------------------

pub enum ScanMsg {
    Progress { value: i32, max: i32, message: String },
    Done {
        entries: Vec<ApplicationUninstallerEntry>,
        startup: Vec<StartupEntryBase>,
    },
    Failed(String),
}

pub enum JunkMsg {
    Progress { fraction: f32, message: String },
    Done(Vec<Arc<dyn IJunkResult>>),
    Failed(String),
}

pub struct JunkState {
    pub show: bool,
    pub loading: bool,
    pub progress: f32,
    pub status: String,
    pub results: Vec<Arc<dyn IJunkResult>>,
    pub checked: HashSet<usize>,
    pub selected: Option<usize>,
    pub rx: Option<Receiver<JunkMsg>>,
    pub program_files_mode: bool,
    pub post_uninstall: bool,
    pub last_removed: usize,
}

impl Default for JunkState {
    fn default() -> Self {
        Self {
            show: false,
            loading: false,
            progress: 0.0,
            status: String::new(),
            results: Vec::new(),
            checked: HashSet::new(),
            selected: None,
            rx: None,
            program_files_mode: false,
            post_uninstall: false,
            last_removed: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartupFilter {
    All,
    Startup,
    Tasks,
    BrowserHelpers,
    Services,
}

pub struct StartupState {
    pub show: bool,
    pub loading: bool,
    pub items: Vec<StartupEntryBase>,
    pub checked: HashSet<usize>,
    pub selected: Option<usize>,
    pub filter: StartupFilter,
    pub rx: Option<Receiver<Vec<StartupEntryBase>>>,
    pub backup_dir: String,
}

impl Default for StartupState {
    fn default() -> Self {
        Self {
            show: false,
            loading: false,
            items: Vec::new(),
            checked: HashSet::new(),
            selected: None,
            filter: StartupFilter::All,
            rx: None,
            backup_dir: String::new(),
        }
    }
}

pub struct UninstallState {
    pub show: bool,
    pub task: Option<Arc<uninstaller::BulkUninstallTask>>,
    pub quiet: bool,
    pub finished: bool,
}

impl Default for UninstallState {
    fn default() -> Self {
        Self {
            show: false,
            task: None,
            quiet: false,
            finished: false,
        }
    }
}

// ---------------------------------------------------------------------------
// BcuApp
// ---------------------------------------------------------------------------

pub struct BcuApp {
    pub ctx: egui::Context,
    pub settings: Settings,
    pub entries: Vec<ApplicationUninstallerEntry>,
    pub visible: Vec<usize>,
    pub rows: Vec<RowItem>,
    pub selected: HashSet<u64>,
    pub checked: HashSet<u64>,
    pub selection_anchor: Option<usize>,
    pub filtering: FilteringState,
    pub active_quick_filter: Option<QuickFilter>,
    pub advanced_list: Option<UninstallList>,
    pub advanced_list_name: Option<String>,
    pub advanced_list_dirty: bool,
    pub sort_column: Column,
    pub sort_order: SortOrder,
    pub tab: MainTab,
    pub icons: HashMap<u64, egui::TextureHandle>,
    pub startup_entries: Vec<StartupEntryBase>,
    pub startup: StartupState,
    pub junk: JunkState,
    pub uninstall: UninstallState,
    pub post_uninstall: Option<PostUninstallFlow>,
    pub dialogs: Dialogs,
    pub ratings: Option<RatingManagerWrapper>,
    pub cert_cache: application_list::CertificateCache,
    pub scan_rx: Option<Receiver<ScanMsg>>,
    pub update_rx: Option<Receiver<Option<(bool, Option<(i32, i32, i32, i32)>)>>>,
    pub scanning: bool,
    pub scan_progress: f32,
    pub scan_message: String,
    pub update_available: Option<String>,
    pub update_checked: bool,
    pub status_override: Option<String>,
    pub data_dir: PathBuf,
    pub last_export_dir: String,
    pub focus_search: bool,
    pub treemap_cache: Option<TreemapCache>,
    pub data_generation: u64,
    pub startup_of_scan: u64,
    pub exiting: bool,
}

pub struct TreemapCache {
    pub generation: u64,
    pub width: i32,
    pub height: i32,
    pub rects: Vec<simple_tree_map::SliceRectangle<usize>>,
}

impl BcuApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .unwrap_or_else(|| PathBuf::from("."));
        let (mut settings, _after_upgrade) = crate::settings::prepare_settings(&exe_dir);
        if !settings.language.is_empty() && !crate::i18n::is_supported(&settings.language) {
            settings.language.clear();
        }
        crate::i18n::set_language(&settings.language);
        let data_dir = default_data_dir();
        let _ = std::fs::create_dir_all(&data_dir);

        crate::theme::apply(&cc.egui_ctx, settings.window_theme);

        let cert_cache = application_list::CertificateCache::new(
            data_dir.join("CertificateCache.xml"),
        );
        cert_cache.load_certificate_cache();

        let mut ratings = RatingManagerWrapper::new(
            settings.misc_user_id,
            settings.misc_user_ratings,
        )
        .ok();
        if let Some(w) = ratings.as_mut() {
            w.manager.deserialize_cache(&data_dir);
            w.misc_rating_cache_date = settings.misc_rating_cache_date;
        }

        let sort_column = Column::from_index(settings.uninstaller_list_sort_column.max(0) as usize);
        let first_start = settings.misc_first_run;

        let mut app = Self {
            ctx: cc.egui_ctx.clone(),
            settings,
            entries: Vec::new(),
            visible: Vec::new(),
            rows: Vec::new(),
            selected: HashSet::new(),
            checked: HashSet::new(),
            selection_anchor: None,
            filtering: FilteringState::default(),
            active_quick_filter: None,
            advanced_list: None,
            advanced_list_name: None,
            advanced_list_dirty: false,
            sort_column,
            sort_order: SortOrder::None,
            tab: MainTab::Apps,
            icons: HashMap::new(),
            startup_entries: Vec::new(),
            startup: StartupState::default(),
            junk: JunkState::default(),
            uninstall: UninstallState::default(),
            post_uninstall: None,
            dialogs: Dialogs::default(),
            ratings,
            cert_cache,
            scan_rx: None,
            update_rx: None,
            scanning: false,
            scan_progress: 0.0,
            scan_message: String::new(),
            update_available: None,
            update_checked: false,
            status_override: None,
            data_dir,
            last_export_dir: String::new(),
            focus_search: false,
            treemap_cache: None,
            data_generation: 0,
            startup_of_scan: 0,
            exiting: false,
        };
        app.dialogs.first_start = first_start;
        app.start_scan();
        if app.settings.misc_check_for_updates && !first_start {
            app.start_update_check();
        }
        app
    }

    pub fn list_settings(&self) -> ListSettings {
        self.settings.list_settings()
    }

    pub fn colors(&self) -> ApplicationListColors {
        ApplicationListColors::pick(self.settings.misc_colorblind)
    }

    // --- Settings lifecycle -------------------------------------------------

    pub fn open_settings(&mut self) {
        self.dialogs.settings_backup = Some(self.settings.clone());
        self.dialogs.settings = true;
    }

    pub fn apply_settings(&mut self) {
        if !self.settings.language.is_empty()
            && !crate::i18n::is_supported(&self.settings.language)
        {
            self.settings.language.clear();
        }
        crate::i18n::set_language(&self.settings.language);
        self.settings.save();
        self.settings.apply_globals();
        if let Some(w) = self.ratings.as_mut() {
            w.misc_user_ratings = self.settings.misc_user_ratings;
            w.misc_rating_cache_date = self.settings.misc_rating_cache_date;
        }
        self.apply_theme();
        self.dialogs.settings_backup = None;
        self.dialogs.settings = false;
        self.rebuild_visible();
        self.repaint();
    }

    pub fn cancel_settings(&mut self) {
        if let Some(backup) = self.dialogs.settings_backup.take() {
            self.settings = backup;
            self.settings.apply_globals();
            crate::i18n::set_language(&self.settings.language);
        }
        self.apply_theme();
        self.dialogs.settings = false;
        self.rebuild_visible();
        self.repaint();
    }

    pub fn apply_theme(&self) {
        crate::theme::apply(&self.ctx, self.settings.window_theme);
    }

    pub fn apply_theme_preview(&self, theme: crate::settings::WindowTheme) {
        crate::theme::apply(&self.ctx, theme);
    }

    pub fn set_window_theme(&mut self, theme: crate::settings::WindowTheme) {
        self.settings.window_theme = theme;
        self.settings.window_use_system_theme =
            theme == crate::settings::WindowTheme::System;
        self.settings.save();
        self.apply_theme();
        self.repaint();
    }

    pub fn save_caches(&mut self) {
        if self.settings.cache_certificates {
            self.cert_cache.save_certificate_cache();
        } else {
            self.cert_cache.clear_chache();
        }
        if !self.settings.cache_app_info {
            let _ = std::fs::remove_file(app_model::config::UninstallToolsGlobalConfig::app_info_cache_path());
        }
        if let Some(w) = &self.ratings {
            let _ = w.manager.serialize_cache(&self.data_dir);
        }
    }

    // --- Notification helpers ----------------------------------------------

    pub fn repaint(&self) {
        self.ctx.request_repaint();
    }

    pub fn message(&mut self, title: impl Into<String>, text: impl Into<String>) {
        self.dialogs.message = Some(MessageBox {
            title: title.into(),
            text: text.into(),
        });
    }

    pub fn confirm(&mut self, title: impl Into<String>, text: impl Into<String>, yes_text: impl Into<String>, action: ConfirmAction) {
        self.dialogs.confirm = Some(ConfirmBox {
            title: title.into(),
            text: text.into(),
            yes_text: yes_text.into(),
            action,
        });
    }

    // --- Scanning ------------------------------------------------------------

    pub fn start_scan(&mut self) {
        if self.scanning {
            return;
        }
        self.scanning = true;
        self.scan_progress = 0.0;
        self.scan_message = tr(app_model::localisation::PROGRESS_REGISTRY);
        self.status_override = Some(tr("Refreshing..."));
        let (tx, rx) = mpsc::channel();
        self.scan_rx = Some(rx);
        let ctx = self.ctx.clone();
        let ctx_cb = ctx.clone();
        let tx_cb = tx.clone();
        std::thread::spawn(move || {
            let cb: ListGenerationCallback = Arc::new(move |p: &ListGenerationProgress| {
                let mut current = p.current_count;
                let max = p.total_count;
                let message = if p.message.is_empty() {
                    p.inner
                        .as_ref()
                        .map(|i| i.message.clone())
                        .unwrap_or_default()
                } else {
                    p.message.clone()
                };
                if current < 0 {
                    current = 0;
                }
                let _ = tx_cb.send(ScanMsg::Progress {
                    value: current,
                    max,
                    message,
                });
                ctx_cb.request_repaint();
                Ok(())
            });
            let result = factory::get_uninstaller_entries(&cb);
            match result {
                Ok(mut entries) => {
                    let startup = engine::startup::get_all_startup_items();
                    factory::attach_startup_entries(&mut entries, &startup);
                    let _ = tx.send(ScanMsg::Done { entries, startup });
                }
                Err(_) => {
                    let _ = tx.send(ScanMsg::Failed(tr("Scan cancelled")));
                }
            }
            ctx.request_repaint();
        });
    }

    /// Uploads an entry's icon on first draw and releases the raw bitmap, so
    /// only rows actually visible pay the conversion/texture cost.
    pub fn ensure_icon_texture(&mut self, entry_index: usize) {
        let Some(id) = self.entries.get(entry_index).map(|e| e.instance_id) else {
            return;
        };
        if self.icons.contains_key(&id) {
            return;
        }
        let Some(bitmap) = self.entries[entry_index].icon_bitmap.take() else {
            return;
        };
        if bitmap.width <= 0 || bitmap.height <= 0 {
            return;
        }
        let w = bitmap.width as usize;
        let h = bitmap.height as usize;
        if bitmap.bgra.len() != w * h * 4 {
            return;
        }
        let mut rgba = vec![0u8; w * h * 4];
        for (src, dst) in bitmap.bgra.chunks_exact(4).zip(rgba.chunks_exact_mut(4)) {
            dst[0] = src[2];
            dst[1] = src[1];
            dst[2] = src[0];
            dst[3] = src[3];
        }
        let image = egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba);
        let texture = self.ctx.load_texture(
            format!("icon:{id}"),
            image,
            egui::TextureOptions::LINEAR,
        );
        self.icons.insert(id, texture);
    }

    fn apply_scan_done(&mut self, entries: Vec<ApplicationUninstallerEntry>, startup: Vec<StartupEntryBase>) {
        self.entries = entries;
        self.startup_entries = startup;
        self.icons.clear();
        let ids: HashSet<u64> = self.entries.iter().map(|e| e.instance_id).collect();
        self.selected.retain(|id| ids.contains(id));
        self.checked.retain(|id| ids.contains(id));
        self.selection_anchor = None;
        self.treemap_cache = None;
        self.startup_of_scan = self.startup_of_scan.wrapping_add(1);
        self.rebuild_visible();
    }

    // --- Filtering & sorting --------------------------------------------------

    pub fn rebuild_visible(&mut self) {
        let settings = self.settings.list_settings();
        let mut visible: Vec<usize> = (0..self.entries.len())
            .filter(|&i| {
                let entry = &self.entries[i];
                if let Some(list) = &self.advanced_list {
                    // An active uninstall list overrides quick filters.
                    if list.filters.is_empty() {
                        self.filtering.list_view_filter(entry, &settings)
                    } else {
                        list.test_entry(entry).unwrap_or(true)
                    }
                } else {
                    self.filtering.list_view_filter(entry, &settings)
                }
            })
            .collect();

        let column = self.sort_column;
        let descending = match self.sort_order {
            SortOrder::Descending => true,
            SortOrder::Ascending | SortOrder::None => false,
        };
        let entries = &self.entries;
        visible.sort_by(|&a, &b| {
            let (na, sa) = sort_key(&entries[a], column, self);
            let (nb, sb) = sort_key(&entries[b], column, self);
            let ord = na.cmp(&nb).then_with(|| sa.cmp(&sb));
            if descending { ord.reverse() } else { ord }
        });
        let use_groups = self.settings.uninstaller_list_use_groups;
        let mut rows: Vec<RowItem> = Vec::with_capacity(visible.len() + 8);
        if use_groups {
            let mut last: Option<String> = None;
            for &i in &visible {
                let key = group_key(&self.entries[i], self.sort_column);
                if let Some(k) = key {
                    if last.as_deref() != Some(k.as_str()) {
                        rows.push(RowItem::Group(k.clone()));
                        last = Some(k);
                    }
                }
                rows.push(RowItem::Entry(i));
            }
        } else {
            for &i in &visible {
                rows.push(RowItem::Entry(i));
            }
        }
        self.rows = rows;
        self.visible = visible;
        self.treemap_cache = None;
        self.data_generation = self.data_generation.wrapping_add(1);
    }

    pub fn set_sort(&mut self, column: Column, order: SortOrder) {
        self.sort_column = column;
        self.sort_order = order;
        self.settings.uninstaller_list_sort_column = column.index() as i32;
        self.settings.uninstaller_list_sort_order = order;
        self.rebuild_visible();
    }

    pub fn toggle_sort(&mut self, column: Column) {
        let order = if self.sort_column == column {
            match self.sort_order {
                SortOrder::Ascending | SortOrder::None => SortOrder::Descending,
                SortOrder::Descending => SortOrder::Ascending,
            }
        } else {
            SortOrder::Ascending
        };
        self.set_sort(column, order);
    }

    fn configure_quick_filter(
        kind: QuickFilter,
        filtering: &mut FilteringState,
        s: &mut Settings,
    ) {
        let cond = |text: &str, target: &str| FilterCondition::new(Some(text), ComparisonMethod::Equals, Some(target));
        let clear = |c: &mut FilterCondition| {
            c.filter_text.clear();
            c.comparison_method = ComparisonMethod::Any;
            c.set_target_property_id("");
            c.invert_results = false;
        };
        match kind {
            QuickFilter::Everything => {
                clear(&mut filtering.condition);
                s.advanced_display_orphans = true;
                s.filter_hide_microsoft = false;
                s.filter_show_system_components = true;
                s.filter_show_protected = true;
                s.filter_show_updates = true;
                s.filter_show_win_features = true;
                s.filter_show_store_apps = true;
                s.filter_show_tweaks = true;
            }
            QuickFilter::Basic => {
                clear(&mut filtering.condition);
                s.advanced_display_orphans = false;
                s.filter_hide_microsoft = true;
                s.filter_show_system_components = false;
                s.filter_show_protected = false;
                s.filter_show_updates = false;
                s.filter_show_win_features = false;
                s.filter_show_store_apps = false;
                s.filter_show_tweaks = false;
            }
            QuickFilter::Advanced => {
                clear(&mut filtering.condition);
                s.advanced_display_orphans = true;
                s.filter_hide_microsoft = false;
                s.filter_show_system_components = true;
                s.filter_show_protected = true;
                s.filter_show_updates = true;
                s.filter_show_win_features = true;
                s.filter_show_store_apps = true;
                s.filter_show_tweaks = true;
            }
            QuickFilter::SystemComponents => {
                let mut c = cond("True", "SystemComponent");
                c.invert_results = false;
                filtering.condition = c;
                s.advanced_display_orphans = false;
                s.filter_hide_microsoft = false;
                s.filter_show_system_components = true;
                s.filter_show_protected = false;
                s.filter_show_updates = false;
                s.filter_show_win_features = true;
                s.filter_show_store_apps = true;
                s.filter_show_tweaks = true;
            }
            QuickFilter::AutomaticallyStarted => {
                filtering.condition = cond("True", "HasStartups");
                s.advanced_display_orphans = true;
                s.filter_hide_microsoft = false;
                s.filter_show_system_components = true;
                s.filter_show_protected = true;
                s.filter_show_updates = true;
                s.filter_show_win_features = true;
                s.filter_show_store_apps = true;
                s.filter_show_tweaks = true;
            }
            QuickFilter::WebBrowsers => {
                filtering.condition = cond("True", "IsWebBrowser");
                s.advanced_display_orphans = true;
                s.filter_hide_microsoft = false;
                s.filter_show_system_components = true;
                s.filter_show_protected = true;
                s.filter_show_updates = true;
                s.filter_show_win_features = true;
                s.filter_show_store_apps = true;
                s.filter_show_tweaks = true;
            }
            QuickFilter::Tweaks => {
                filtering.condition = cond("True", "IsScriptTweak");
                s.advanced_display_orphans = true;
                s.filter_hide_microsoft = false;
                s.filter_show_system_components = true;
                s.filter_show_protected = true;
                s.filter_show_updates = true;
                s.filter_show_win_features = true;
                s.filter_show_store_apps = true;
                s.filter_show_tweaks = true;
            }
            QuickFilter::Updates => {
                s.filter_show_updates = true;
                filtering.condition = cond("True", "IsUpdate");
            }
            QuickFilter::Protected => {
                s.filter_show_protected = true;
                filtering.condition = cond("True", "IsProtected");
            }
            QuickFilter::Invalid => {
                s.advanced_test_invalid = true;
                filtering.condition = cond("False", "IsValid");
            }
            QuickFilter::Orphans => {
                s.advanced_display_orphans = true;
                filtering.condition = cond("True", "IsOrphaned");
            }
        }
    }

    pub fn apply_quick_filter(&mut self, kind: QuickFilter) {
        self.advanced_list = None;
        self.advanced_list_name = None;
        self.advanced_list_dirty = false;
        Self::configure_quick_filter(kind, &mut self.filtering, &mut self.settings);
        self.active_quick_filter = Some(kind);
        self.rebuild_visible();
        self.repaint();
    }

    pub fn quick_filter_count(&self, kind: QuickFilter) -> usize {
        let mut filtering = self.filtering.clone();
        let mut settings = self.settings.clone();
        Self::configure_quick_filter(kind, &mut filtering, &mut settings);
        let ls = settings.list_settings();
        self.entries
            .iter()
            .filter(|e| filtering.list_view_filter(e, &ls))
            .count()
    }

    // --- Selection helpers ----------------------------------------------------

    pub fn entry_by_id(&self, id: u64) -> Option<&ApplicationUninstallerEntry> {
        self.entries.iter().find(|e| e.instance_id == id)
    }

    pub fn entry_by_id_mut(&mut self, id: u64) -> Option<&mut ApplicationUninstallerEntry> {
        self.entries.iter_mut().find(|e| e.instance_id == id)
    }

    pub fn target_ids(&self) -> Vec<u64> {
        if self.settings.uninstaller_list_use_checkboxes {
            let checked: Vec<u64> = self
                .visible
                .iter()
                .map(|&i| self.entries[i].instance_id)
                .filter(|id| self.checked.contains(id))
                .collect();
            if !checked.is_empty() {
                return checked;
            }
        }
        let mut ids: Vec<u64> = self
            .selected
            .iter()
            .copied()
            .filter(|id| self.entries.iter().any(|e| e.instance_id == *id))
            .collect();
        ids.sort_unstable();
        ids
    }

    pub fn target_entries(&self) -> Vec<ApplicationUninstallerEntry> {
        let ids: HashSet<u64> = self.target_ids().into_iter().collect();
        self.entries
            .iter()
            .filter(|e| ids.contains(&e.instance_id))
            .cloned()
            .collect()
    }

    pub fn select_all(&mut self) {
        for &i in &self.visible {
            self.selected.insert(self.entries[i].instance_id);
        }
    }

    pub fn deselect_all(&mut self) {
        self.selected.clear();
        self.checked.clear();
        self.selection_anchor = None;
    }

    pub fn invert_selection(&mut self) {
        for &i in &self.visible {
            let id = self.entries[i].instance_id;
            if !self.selected.remove(&id) {
                self.selected.insert(id);
            }
        }
    }

    pub fn selected_entries(&self) -> Vec<ApplicationUninstallerEntry> {
        self.entries
            .iter()
            .filter(|e| self.selected.contains(&e.instance_id))
            .cloned()
            .collect()
    }

    pub fn selected_size_text(&self) -> String {
        let total = application_list::sum_sizes(
            self.entries
                .iter()
                .filter(|e| self.selected.contains(&e.instance_id)),
        );
        if total == FileSize::EMPTY {
            String::new()
        } else {
            total.to_string()
        }
    }

    pub fn status_text(&self) -> String {
        let selected = self.selected.len();
        let total = self.entries.len();
        let filtered = self.visible.len();
        let size = application_list::sum_sizes(
            self.visible.iter().map(|&i| &self.entries[i]),
        );
        let mut parts = Vec::new();
        if selected > 0 {
            let selected_s = selected.to_string();
            parts.push(tr_args("{count} uninstallers selected", &[("count", &selected_s)]));
        } else {
            parts.push(tr("Ready"));
        }
        let total_s = total.to_string();
        let filtered_s = filtered.to_string();
        if filtered == total {
            parts.push(tr_args("{count} uninstallers in total", &[("count", &total_s)]));
        } else {
            parts.push(tr_args(
                "{total} uninstallers in total, {filtered} shown",
                &[("total", &total_s), ("filtered", &filtered_s)],
            ));
        }
        let s = size.to_string();
        if !s.is_empty() {
            parts.push(s);
        }
        parts.join(" | ")
    }

    // --- Cell text and sort keys ---------------------------------------------

    pub fn cell_text(&self, entry: &ApplicationUninstallerEntry, column: Column) -> String {
        let ls = self.settings.list_settings();
        match column {
            Column::Name => entry.display_name(),
            Column::CustomNote => entry.custom_note(),
            Column::Publisher => entry.publisher.clone().unwrap_or_default(),
            Column::Certificate => application_list::application_certificate_text(Some(entry), &ls),
            Column::UserRating => self.rating_text(entry),
            Column::Version => entry.display_version.clone().unwrap_or_default(),
            Column::InstallDate => application_list::install_date_text(entry),
            Column::Size => application_list::aspect_to_string_converter(application_list::column_size_aspect(entry)),
            Column::Startup => application_list::bool_to_yes_no(Some(entry.has_startups())).to_string(),
            Column::Bit64 => format!("{:?}", entry.is64_bit),
            Column::UninstallString => application_list::column_uninstall_string(entry, app_model::config::UninstallToolsGlobalConfig::assembly_location()),
            Column::AboutUrl => entry.about_url.clone().unwrap_or_default(),
            Column::InstallSource => entry.install_source().unwrap_or_default().to_string(),
            Column::InstallLocation => entry.install_location().unwrap_or_default().to_string(),
            Column::UninstallerKind => rcu_functions::properties::uninstaller_type_localised_name(entry.uninstaller_kind).to_string(),
            Column::SystemComponent => application_list::bool_to_yes_no(Some(entry.system_component)).to_string(),
            Column::Protected => application_list::bool_to_yes_no(Some(entry.is_protected)).to_string(),
            Column::Integrity => application_list::application_integrity_text_pretty(Some(entry)),
            Column::RegistryKey => entry.registry_path.clone().unwrap_or_default(),
            Column::ProductCode => application_list::column_guid_aspect(entry),
            Column::QuietUninstallString => application_list::column_quiet_uninstall_string(entry, app_model::config::UninstallToolsGlobalConfig::assembly_location()),
        }
    }

    pub fn rating_text(&self, entry: &ApplicationUninstallerEntry) -> String {
        if !self.settings.misc_user_ratings {
            return application_list::NOT_AVAILABLE.to_string();
        }
        match &self.ratings {
            Some(w) => w
                .column_rating(entry.rating_id().as_deref())
                .render_to_string(),
            None => application_list::NOT_AVAILABLE.to_string(),
        }
    }

    pub fn row_back_color(&self, entry: &ApplicationUninstallerEntry) -> Option<egui::Color32> {
        let ls = self.settings.list_settings();
        let argb = application_list::application_back_color(entry, &ls)?;
        Some(argb_to_color(argb))
    }

    // --- Dialogs / clipboard / files -----------------------------------------

    pub fn open_properties(&mut self, id: u64) {
        let Some(entry) = self.entry_by_id(id).cloned() else {
            return;
        };
        let tab = InfoType::Overview;
        let rows = rcu_functions::properties::get_info(&entry, tab);
        self.dialogs.properties = Some(PropertiesDialog {
            id,
            entry_name: entry.display_name(),
            tab,
            rows,
            loaded_tab: Some(tab),
        });
    }

    pub fn copy_full_information(&mut self) {
        let items = self.selected_entries();
        self.copy_with(rcu_functions::tools::import_export::full_information_text(&items));
    }

    pub fn copy_with(&mut self, text: Option<String>) {
        match text {
            Some(t) => match crate::clipboard::set_text(&t) {
                Ok(()) => self.status_override = Some(tr("Copied to clipboard")),
                Err(e) => self.message(tr("Clipboard"), e),
            },
            None => self.message(tr("Clipboard"), tr("Nothing to copy")),
        }
    }

    pub fn copy_choice(&mut self, choice: usize) {
        let items = self.selected_entries();
        use rcu_functions::tools::import_export as ie;
        let text = match choice {
            0 => ie::full_information_text(&items),
            1 => ie::names_text(&items),
            2 => ie::reg_keys_text(&items),
            3 => ie::uninstall_strings_text(&items),
            _ => ie::guids_text(&items),
        };
        self.copy_with(text);
    }

    pub fn open_path_prompt(&mut self, purpose: PathPurpose, title: &str, hint: &str, initial: &str) {
        self.dialogs.path_prompt = Some(PathPrompt {
            title: title.to_string(),
            hint: hint.to_string(),
            text: initial.to_string(),
            purpose,
        });
    }

    pub fn handle_path_prompt(&mut self, purpose: PathPurpose, path: &str) {
        let path = path.trim().trim_matches('"').to_string();
        if path.is_empty() {
            return;
        }
        match purpose {
            PathPurpose::OpenList => self.load_uninstaller_list(&path),
            PathPurpose::SaveList => self.save_uninstaller_list(&path),
            PathPurpose::ExportXml => self.export_entries(&path, false),
            PathPurpose::ExportJson => self.export_entries(&path, true),
            PathPurpose::BackupRegistry => self.backup_registry(&path),
            PathPurpose::JunkBackupFolder => {
                if self.junk.checked.is_empty() {
                    self.message(tr("Backup"), tr("Nothing selected"));
                } else {
                    self.ask_confirm_junk(true);
                }
            }
            PathPurpose::ScanDirectory => self.scan_directory(&path),
        }
    }

    pub fn load_uninstaller_list(&mut self, path: &str) {
        match UninstallList::read_from_file(path) {
            Ok(list) => {
                self.advanced_list = Some(list);
                self.active_quick_filter = None;
                self.advanced_list_name = Some(
                    Path::new(path)
                        .file_name()
                        .map(|s| s.to_string_lossy().to_string())
                        .unwrap_or_else(|| path.to_string()),
                );
                self.advanced_list_dirty = false;
                self.rebuild_visible();
                self.repaint();
            }
            Err(e) => self.message(tr("Failed to load uninstaller list"), e.to_string()),
        }
    }

    pub fn save_uninstaller_list(&mut self, path: &str) {
        // Save the current effective filter set as an UninstallList.
        let filters = self
            .filtering
            .generate_equivalent_filter(&self.settings.list_settings());
        let mut list = self.advanced_list.clone().unwrap_or_default();
        list.filters = filters;
        // Always include an explicit include-all filter first.
        let mut base = UninstallList::new();
        base.add_filter_texts(&[]);
        if base.filters.is_empty() && list.filters.is_empty() {
            let _ = list.serialize();
        }
        match list.save_to_file(path) {
            Ok(()) => {
                self.advanced_list_name = Some(
                    Path::new(path)
                        .file_name()
                        .map(|s| s.to_string_lossy().to_string())
                        .unwrap_or_else(|| path.to_string()),
                );
                self.advanced_list_dirty = false;
                self.status_override = Some(tr("Uninstaller list saved"));
            }
            Err(e) => self.message(tr("Failed to save uninstaller list"), e.to_string()),
        }
    }

    pub fn export_entries(&mut self, path: &str, json: bool) {
        let items = self.target_entries();
        if items.is_empty() {
            self.message(tr("Export failed"), tr("Nothing to export"));
            return;
        }
        let result = if json {
            app_model::serializer::serialize_application_entries_to_json_file(path, &items)
        } else {
            app_model::serializer::serialize_application_entries_to_file(path, &items)
        };
        match result {
            Ok(()) => {
                let count = items.len().to_string();
                self.status_override = Some(tr_args("Exported {count} applications", &[("count", &count)]));
            }
            Err(e) => self.message(tr("Export failed"), e),
        }
    }

    pub fn backup_registry(&mut self, path: &str) {
        let items = self.selected_entries();
        let paths: Vec<String> = items
            .iter()
            .filter_map(|e| e.registry_path.clone())
            .filter(|p| !p.is_empty())
            .collect();
        if paths.is_empty() {
            self.message(tr("Backup failed"), tr("Nothing to back up"));
            return;
        }
        match kloc_tools::tools::registry_tools::export_registry_multi(path, &paths) {
            Ok(true) => self.status_override = Some(tr("Registry backup saved")),
            Ok(false) => self.message(tr("Backup failed"), tr("Failed to export the selected registry keys")),
            Err(e) => self.message(tr("Backup failed"), e.to_string()),
        }
    }

    pub fn scan_directory(&mut self, path: &str) {
        // Move the list out instead of cloning every entry (icon bitmaps
        // included) just to run the duplicate-location check.
        let existing = std::mem::take(&mut self.entries);
        let mut found = engine::factory::directory_factory::DirectoryFactory::try_create_from_directory(
            Path::new(path),
            &existing,
        );
        self.entries = existing;
        if found.is_empty() {
            self.message(tr("No applications found"), tr("No applications were found in the selected directory"));
            return;
        }
        self.entries.append(&mut found);
        self.rebuild_visible();
        self.status_override = Some(tr_args("Added applications from {path}", &[("path", path)]));
    }

    // --- Uninstall flow -------------------------------------------------------

    pub fn request_uninstall(&mut self, quiet: bool, safe_mode: bool) {
        let ids = self.target_ids();
        if ids.is_empty() {
            self.message(tr("Uninstall"), tr("No applications selected"));
            return;
        }
        let entries = self.target_entries();
        let protected: Vec<String> = entries
            .iter()
            .filter(|e| e.is_protected)
            .map(|e| e.display_name())
            .collect();
        if !protected.is_empty() && !self.settings.advanced_disable_protection {
            self.message(
                tr("Protected applications"),
                tr_args(
                    "Some of the selected applications are protected and will not be uninstalled:\n{list}",
                    &[("list", &protected.join("\n"))],
                ),
            );
        }
        let loud = entries
            .iter()
            .filter(|e| !e.quiet_uninstall_possible())
            .count();
        let count = ids.len().to_string();
        let mut text = tr_args("Uninstall {count} selected application(s)?", &[("count", &count)]);
        if quiet {
            text.push('\n');
            text.push_str(&tr("Quiet uninstall will be attempted for every application."));
            if loud > 0 {
                let loud_s = loud.to_string();
                text.push('\n');
                text.push_str(&tr_args(
                    "{count} application(s) do not have a quiet uninstaller and will run visibly.",
                    &[("count", &loud_s)],
                ));
            }
        }
        if safe_mode {
            text.push('\n');
            text.push_str(&tr("Manual uninstall mode: the uninstaller will be launched without automation."));
        }
        let yes = if quiet { tr("Uninstall quietly") } else { tr("Uninstall") };
        self.confirm(
            tr("Uninstall application"),
            text,
            yes,
            ConfirmAction::Uninstall { ids, quiet, safe_mode },
        );
    }

    pub fn begin_uninstall(&mut self, ids: Vec<u64>, quiet: bool, safe_mode: bool) {
        let id_set: HashSet<u64> = ids.into_iter().collect();
        let targets: Vec<ApplicationUninstallerEntry> = self
            .entries
            .iter()
            .filter(|e| id_set.contains(&e.instance_id))
            .cloned()
            .collect();
        if targets.is_empty() {
            return;
        }
        let mut bulk_entries = Vec::with_capacity(targets.len());
        for entry in targets {
            let silent_possible = quiet || entry.quiet_uninstall_possible();
            if entry.is_protected && !self.settings.advanced_disable_protection {
                continue;
            }
            bulk_entries.push(Arc::new(BulkUninstallEntry::new(
                entry,
                silent_possible,
                uninstaller::UninstallStatus::Waiting,
            )));
        }
        if bulk_entries.is_empty() {
            self.message(tr("Uninstall"), tr("There are no applications that can be uninstalled"));
            return;
        }
        let config = BulkUninstallConfiguration::new(
            self.settings.advanced_disable_protection,
            quiet && !safe_mode,
            self.settings.advanced_simulate,
            quiet && !safe_mode && self.settings.quiet_auto_kill_stuck,
            quiet && !safe_mode && self.settings.quiet_retry_failed_once,
        );
        let task = uninstaller::create_bulk_uninstall_task(bulk_entries, config);
        if self.settings.uninstall_concurrency {
            task.set_concurrent_uninstaller_count(self.settings.uninstall_concurrent_max_count.max(1));
            task.set_one_loud_limit(self.settings.uninstall_concurrent_one_loud);
        } else {
            task.set_concurrent_uninstaller_count(1);
        }
        if quiet && !safe_mode {
            // The restore point prompt runs through the same engine helper as
            // the C# bulk uninstaller; in the GUI the user already confirmed.
            let count = task.all_uninstallers_list().len() as i32;
            let _ = rcu_functions::tools::system_restore::begin_sys_restore(
                count,
                false,
                || true,
                |_| true,
            );
        }
        if self.settings.external_enable && !self.settings.external_pre_commands.trim().is_empty() {
            self.status_override = Some(tr("Running pre-uninstall commands..."));
            self.repaint();
            let failures =
                crate::external_tools::run_external_commands(&self.settings.external_pre_commands);
            if !failures.is_empty() {
                self.message(tr("External execute failed"), failures.join("\n\n"));
            }
        }
        task.start();
        self.uninstall = UninstallState {
            show: true,
            task: Some(task),
            quiet,
            finished: false,
        };
        self.repaint();
    }

    pub fn poll_uninstall(&mut self) {
        let Some(task) = self.uninstall.task.clone() else {
            return;
        };
        if !self.uninstall.finished && task.finished() {
            self.uninstall.finished = true;
            self.repaint();
        }
        if self.uninstall.show && !self.uninstall.finished {
            self.ctx.request_repaint_after(std::time::Duration::from_millis(150));
        }
    }

    pub fn close_uninstall_window(&mut self) {
        self.uninstall.show = false;
        if self.uninstall.finished {
            if self.uninstall.quiet {
                rcu_functions::tools::system_restore::end_sys_restore();
            }
            let targets: Vec<ApplicationUninstallerEntry> = self
                .uninstall
                .task
                .as_ref()
                .map(|task| {
                    task.all_uninstallers_list()
                        .iter()
                        .filter(|bulk| match bulk.current_status() {
                            uninstaller::UninstallStatus::Completed
                            | uninstaller::UninstallStatus::Invalid => true,
                            uninstaller::UninstallStatus::Skipped => {
                                !bulk.uninstaller_entry().reg_key_still_exists()
                            }
                            _ => false,
                        })
                        .map(|bulk| bulk.uninstaller_entry().clone())
                        .collect()
                })
                .unwrap_or_default();
            self.uninstall.task = None;
            self.status_override = None;
            self.post_uninstall = Some(PostUninstallFlow { targets });
            match self.settings.messages_remove_junk {
                YesNoAsk::Yes => self.begin_post_uninstall_junk_scan(),
                YesNoAsk::Ask => {
                    self.dialogs.junk_prompt = Some(JunkPrompt { remember: false });
                    self.repaint();
                }
                YesNoAsk::No => self.finish_post_uninstall(),
            }
        }
    }

    /// Applies the answer to `MessageBoxes.LookForJunkQuestion`.
    pub fn answer_junk_prompt(&mut self, yes: bool, remember: bool) {
        if remember {
            self.settings.messages_remove_junk = if yes { YesNoAsk::Yes } else { YesNoAsk::No };
            self.settings.save();
        }
        if yes {
            self.begin_post_uninstall_junk_scan();
        } else {
            self.finish_post_uninstall();
        }
    }

    pub fn begin_post_uninstall_junk_scan(&mut self) {
        let Some(flow) = &self.post_uninstall else {
            return;
        };
        let targets = flow.targets.clone();
        let all_valid: Vec<ApplicationUninstallerEntry> = self
            .entries
            .iter()
            .filter(|entry| entry.reg_key_still_exists())
            .cloned()
            .collect();
        self.start_junk_scan_internal(false, targets, all_valid, true);
    }

    /// Runs external post-uninstall commands, then refreshes the list
    /// (the trailing part of the C# `finally` block).
    pub fn finish_post_uninstall(&mut self) {
        if self.post_uninstall.take().is_none() {
            return;
        }
        self.junk.post_uninstall = false;
        if self.settings.external_enable
            && !self.settings.external_post_commands.trim().is_empty()
        {
            self.status_override = Some(tr("Running post-uninstall commands..."));
            self.repaint();
            let failures =
                crate::external_tools::run_external_commands(&self.settings.external_post_commands);
            if !failures.is_empty() {
                self.message(tr("External execute failed"), failures.join("\n\n"));
            }
        }
        self.start_scan();
    }

    // --- Registry key deletion / rename ---------------------------------------

    pub fn request_delete_registry_keys(&mut self) {
        let entries = self.selected_entries();
        if entries.is_empty() {
            return;
        }
        let ids: Vec<u64> = entries.iter().map(|e| e.instance_id).collect();
        let protected: Vec<String> = entries
            .iter()
            .filter(|e| e.is_protected)
            .map(|e| e.display_name())
            .collect();
        if !protected.is_empty() && !self.settings.advanced_disable_protection {
            self.message(
                tr("Protected applications"),
                tr_args(
                    "Some selected applications are protected and will be skipped:\n{list}",
                    &[("list", &protected.join("\n"))],
                ),
            );
        }
        let count = entries.iter().filter(|e| e.is_registered && (!e.is_protected || self.settings.advanced_disable_protection)).count();
        if count == 0 {
            self.message(tr("Delete registry entries"), tr("No removable registry entries selected"));
            return;
        }
        let count_s = count.to_string();
        self.confirm(
            tr("Delete registry entries"),
            tr_args(
                "Delete the registry entries of {count} selected application(s)? They will be rediscovered on the next scan if the uninstaller still exists.",
                &[("count", &count_s)],
            ),
            tr("Delete"),
            ConfirmAction::DeleteRegistryKeys { ids },
        );
    }

    pub fn delete_registry_keys(&mut self, ids: Vec<u64>) {
        let id_set: HashSet<u64> = ids.into_iter().collect();
        let mut errors = Vec::new();
        for entry in &self.entries {
            if !id_set.contains(&entry.instance_id) || !entry.is_registered {
                continue;
            }
            if entry.is_protected && !self.settings.advanced_disable_protection {
                continue;
            }
            let Some(path) = entry.registry_path.as_deref() else {
                continue;
            };
            if let Err(e) = kloc_tools::tools::registry_tools::remove_registry_key(path) {
                errors.push(format!("{}: {}", entry.display_name(), e));
            }
        }
        if errors.is_empty() {
            self.start_scan();
        } else {
            self.message(tr("Failed to delete some registry entries"), errors.join("\n"));
        }
    }

    // --- Junk -----------------------------------------------------------------

    pub fn start_junk_scan(&mut self, program_files: bool) {
        if self.junk.loading || self.junk.post_uninstall {
            return;
        }
        let targets = self.target_entries();
        if !program_files && targets.is_empty() {
            self.message(tr("Leftover removal"), tr("No applications selected"));
            return;
        }
        let all = self.entries.clone();
        self.start_junk_scan_internal(program_files, targets, all, false);
    }

    fn start_junk_scan_internal(
        &mut self,
        program_files: bool,
        targets: Vec<ApplicationUninstallerEntry>,
        all: Vec<ApplicationUninstallerEntry>,
        post_uninstall: bool,
    ) {
        self.junk = JunkState {
            show: true,
            loading: true,
            progress: 0.0,
            status: if post_uninstall {
                tr("Searching for leftovers...")
            } else {
                tr(app_model::localisation::JUNK_PROGRESS_STARTUP)
            },
            results: Vec::new(),
            checked: HashSet::new(),
            selected: None,
            rx: None,
            program_files_mode: program_files,
            post_uninstall,
            last_removed: 0,
        };
        let (tx, rx) = mpsc::channel();
        self.junk.rx = Some(rx);
        let ctx = self.ctx.clone();
        let ctx_cb = ctx.clone();
        let tx_cb = tx.clone();
        std::thread::spawn(move || {
            let cb: ListGenerationCallback = Arc::new(move |p: &ListGenerationProgress| {
                let mut value = p.current_count;
                let mut max = p.total_count;
                if let Some(inner) = &p.inner {
                    value = inner.current_count;
                    max = inner.total_count;
                }
                let fraction = if max > 0 { (value as f32 / max as f32).clamp(0.0, 1.0) } else { 0.0 };
                let _ = tx_cb.send(JunkMsg::Progress {
                    fraction,
                    message: p.message.clone(),
                });
                ctx_cb.request_repaint();
                Ok(())
            });
            let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                if program_files {
                    engine::junk::find_program_files_junk(&all)
                } else {
                    let arcs: Vec<Arc<ApplicationUninstallerEntry>> =
                        targets.into_iter().map(Arc::new).collect();
                    engine::junk::find_junk(&arcs, &all, &cb)
                }
            }));
            match outcome {
                Ok(results) => {
                    let _ = tx.send(JunkMsg::Done(results));
                }
                Err(_) => {
                    let _ = tx.send(JunkMsg::Failed(tr("Junk scan failed")));
                }
            }
            ctx.request_repaint();
        });
    }

    pub fn drain_junk(&mut self) {
        let mut messages = Vec::new();
        if let Some(rx) = &self.junk.rx {
            while let Ok(m) = rx.try_recv() {
                messages.push(m);
            }
        }
        for m in messages {
            match m {
                JunkMsg::Progress { fraction, message } => {
                    self.junk.progress = fraction;
                    if !message.is_empty() {
                        self.junk.status = message;
                    }
                }
                JunkMsg::Done(mut results) => {
                    results.sort_by(|a, b| junk_order(&**a).cmp(&junk_order(&**b)));
                    self.junk.loading = false;
                    self.junk.rx = None;
                    self.junk.progress = 1.0;
                    let has_showable = results.iter().any(|r| {
                        self.settings.messages_show_all_bad_junk
                            || r.confidence().get_raw_confidence() >= 0
                    });
                    if self.junk.post_uninstall && !has_showable {
                        self.junk.results = Vec::new();
                        self.junk.show = false;
                        if self.settings.messages_remove_junk != YesNoAsk::Yes {
                            self.message(
                                tr("Leftover removal"),
                                format!(
                                    "{}\n\n{}",
                                    tr("No leftovers were found"),
                                    tr("No leftovers were found. There still might be some residue left so you can run a temporary file cleaner like BleachBit.")
                                ),
                            );
                        }
                        self.finish_post_uninstall();
                        continue;
                    }
                    self.junk.results = results;
                    self.junk.checked.clear();
                    for (i, r) in self.junk.results.iter().enumerate() {
                        if matches!(
                            r.confidence().get_confidence(),
                            app_model::junk::confidence::ConfidenceLevel::Good
                                | app_model::junk::confidence::ConfidenceLevel::VeryGood
                        ) {
                            self.junk.checked.insert(i);
                        }
                    }
                    let count = self.junk.results.len().to_string();
                    self.junk.status = tr_args("Found {count} junk items", &[("count", &count)]);
                }
                JunkMsg::Failed(e) => {
                    self.junk.loading = false;
                    self.junk.rx = None;
                    self.message(tr("Junk scan failed"), e);
                    if self.junk.post_uninstall {
                        self.junk.show = false;
                        self.finish_post_uninstall();
                    }
                }
            }
        }
        if self.junk.loading {
            self.ctx.request_repaint_after(std::time::Duration::from_millis(150));
        }
    }

    pub fn ask_confirm_junk(&mut self, backup: bool) {
        if self.junk.checked.is_empty() {
            self.message(tr("Leftover removal"), tr("No junk items selected"));
            return;
        }
        let action = ConfirmAction::DeleteJunk { all: false, backup };
        let count = self.junk.checked.len().to_string();
        if backup {
            self.confirm(
                tr("Backup junk"),
                tr_args(
                    "Back up {count} selected junk item(s) to a folder instead of deleting them?",
                    &[("count", &count)],
                ),
                tr("Back up"),
                action,
            );
        } else if self.settings.advanced_simulate {
            self.confirm(
                tr("Simulate junk removal"),
                tr_args(
                    "Simulation mode is enabled. Simulate removing {count} selected junk item(s)?",
                    &[("count", &count)],
                ),
                tr("Simulate"),
                action,
            );
        } else {
            self.confirm(
                tr("Remove junk"),
                tr_args(
                    "Permanently remove {count} selected junk item(s)? This cannot be undone.",
                    &[("count", &count)],
                ),
                tr("Remove"),
                action,
            );
        }
    }

    pub fn run_junk_action(&mut self, all: bool, backup: bool) {
        let indices: Vec<usize> = if all {
            (0..self.junk.results.len()).collect()
        } else {
            let mut v: Vec<usize> = self.junk.checked.iter().copied().collect();
            v.sort_unstable();
            v
        };
        if indices.is_empty() {
            return;
        }
        let backup_dir = if backup {
            if self.startup.backup_dir.is_empty() {
                let p = Path::new(&self.last_export_dir).join("RustyCrapUninstallerBackup");
                p.to_string_lossy().to_string()
            } else {
                Path::new(&self.startup.backup_dir)
                    .join("RustyCrapUninstallerBackup")
                    .to_string_lossy()
                    .to_string()
            }
        } else {
            String::new()
        };
        if backup {
            let _ = std::fs::create_dir_all(&backup_dir);
        }
        let mut removed = 0usize;
        let mut errors = Vec::new();
        for &idx in &indices {
            let Some(item) = self.junk.results.get(idx) else {
                continue;
            };
            if self.settings.advanced_simulate && !backup {
                removed += 1;
                continue;
            }
            let result = if backup {
                item.backup(&backup_dir)
            } else {
                item.delete()
            };
            match result {
                Ok(()) => removed += 1,
                Err(e) => errors.push(format!("{}: {}", item.get_display_name(), e)),
            }
        }
        self.junk.last_removed = removed;
        if !errors.is_empty() {
            let text = errors.join("\n");
            self.message(tr("Some junk items could not be processed"), text);
        }
        let removed_s = removed.to_string();
        if backup {
            self.status_override = Some(tr_args(
                "Backed up {count} junk item(s) to {path}",
                &[("count", &removed_s), ("path", &backup_dir)],
            ));
        } else {
            self.status_override = Some(tr_args("Removed {count} junk item(s)", &[("count", &removed_s)]));
        }
        self.junk.checked.clear();
        if self.junk.post_uninstall {
            self.junk.show = false;
            self.finish_post_uninstall();
        }
        self.repaint();
    }

    // --- Startup manager ------------------------------------------------------

    pub fn open_startup_manager(&mut self, reload: bool) {
        self.startup.show = true;
        if reload || self.startup.items.is_empty() {
            self.startup.loading = true;
            let (tx, rx) = mpsc::channel();
            self.startup.rx = Some(rx);
            let ctx = self.ctx.clone();
            std::thread::spawn(move || {
                let items = engine::startup::get_all_startup_items();
                let _ = tx.send(items);
                ctx.request_repaint();
            });
        }
    }

    pub fn drain_startup(&mut self) {
        let received = self.startup.rx.as_ref().and_then(|rx| rx.try_recv().ok());
        if let Some(items) = received {
            self.startup.items = items;
            self.startup.loading = false;
            self.startup.rx = None;
            self.startup.checked.clear();
            self.startup.selected = None;
        }
        if self.startup.loading {
            self.ctx.request_repaint_after(std::time::Duration::from_millis(150));
        }
    }

    pub fn filtered_startup_indices(&self) -> Vec<usize> {
        use app_model::startup::StartupKind;
        self.startup
            .items
            .iter()
            .enumerate()
            .filter(|(_, e)| match self.startup.filter {
                StartupFilter::All => true,
                StartupFilter::Startup => matches!(e.kind, StartupKind::Normal),
                StartupFilter::Tasks => matches!(e.kind, StartupKind::Task { .. }),
                StartupFilter::BrowserHelpers => matches!(e.kind, StartupKind::Browser { .. }),
                StartupFilter::Services => matches!(e.kind, StartupKind::Service),
            })
            .map(|(i, _)| i)
            .collect()
    }

    pub fn request_delete_startups(&mut self) {
        if self.startup.checked.is_empty() {
            self.message(
                tr(app_model::localisation::STARTUP_MANAGER_MESSAGE_DELETE_TITLE),
                tr("No startup entries selected"),
            );
            return;
        }
        let indices: Vec<usize> = self.startup.checked.iter().copied().collect();
        let count = indices.len().to_string();
        let body = format!(
            "{}\n\n{}\n\n{}",
            tr(app_model::localisation::STARTUP_MANAGER_MESSAGE_DELETE_HEADER),
            tr(app_model::localisation::STARTUP_MANAGER_MESSAGE_DELETE_DETAILS),
            tr_args("{count} item(s) selected.", &[("count", &count)]),
        );
        self.confirm(
            tr(app_model::localisation::STARTUP_MANAGER_MESSAGE_DELETE_TITLE),
            body,
            tr("Remove"),
            ConfirmAction::DeleteStartups { indices },
        );
    }

    pub fn delete_startups(&mut self, indices: Vec<usize>) {
        let mut errors = Vec::new();
        for idx in indices {
            let Some(entry) = self.startup.items.get_mut(idx) else {
                continue;
            };
            let name = entry.to_display_string().unwrap_or_default();
            if entry.backup_path.is_none() {
                let dir = if self.startup.backup_dir.is_empty() {
                    default_data_dir().join("StartupBackups").to_string_lossy().to_string()
                } else {
                    self.startup.backup_dir.clone()
                };
                let _ = std::fs::create_dir_all(&dir);
                engine::startup::create_backup(entry, &dir);
            }
            let existed = engine::startup::entry_still_exists(entry);
            if existed {
                engine::startup::delete_entry(entry);
                if engine::startup::entry_still_exists(entry) {
                    errors.push(tr_args("Failed to remove {name}", &[("name", &name)]));
                }
            }
        }
        self.startup.checked.clear();
        if errors.is_empty() {
            self.status_override = Some(tr("Startup entries removed"));
            self.open_startup_manager(true);
        } else {
            self.message(tr("Startup manager"), errors.join("\n"));
        }
    }

    // --- Ratings --------------------------------------------------------------

    pub fn apply_rating(&mut self, choice: i32) {
        let rating = match choice {
            -10 => UninstallerRating::Bad,
            10 => UninstallerRating::Good,
            _ => UninstallerRating::Neutral,
        };
        let entries = self.selected_entries();
        if entries.is_empty() {
            return;
        }
        let Some(w) = self.ratings.as_mut() else {
            self.message(tr("Rating"), tr("Rating manager is unavailable"));
            return;
        };
        let count = w.apply_rate(&entries, rating);
        let _ = w.manager.serialize_cache(&self.data_dir);
        let count_s = count.to_string();
        self.status_override = Some(tr_args("Rated {count} application(s)", &[("count", &count_s)]));
        self.rebuild_visible();
    }

    // --- Update check ---------------------------------------------------------

    pub fn start_update_check(&mut self) {
        if self.update_rx.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.update_rx = Some(rx);
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let mut result = None;
            if rcu_functions::tools::online_search::is_network_available() {
                let available = update_grabber::is_update_available(update_grabber::ASSEMBLY_VERSION);
                if let Some((true, Some(v))) = available {
                    result = Some((true, Some((v.0, v.1, v.2, v.3))));
                } else {
                    result = Some((false, None));
                }
            }
            let _ = tx.send(result);
            ctx.request_repaint();
        });
    }

    pub fn drain_update(&mut self) {
        let received = self.update_rx.as_ref().and_then(|rx| rx.try_recv().ok());
        if let Some(result) = received {
            self.update_rx = None;
            self.update_checked = true;
            if let Some((true, Some((a, b, c, d)))) = result {
                self.update_available = Some(format!("{a}.{b}.{c}.{d}"));
            }
        }
    }

    pub fn open_online_search(&mut self, service: OnlineService) {
        let items = self.selected_entries();
        if items.is_empty() {
            self.message(tr("Online search"), tr("No applications selected"));
            return;
        }
        let urls = match service {
            OnlineService::Google => rcu_functions::tools::online_search::search_google_urls(&items),
            OnlineService::FileHippo => rcu_functions::tools::online_search::search_filehippo_urls(&items),
            OnlineService::SourceForge => rcu_functions::tools::online_search::search_sourceforge_urls(&items),
            OnlineService::FossHub => rcu_functions::tools::online_search::search_fosshub_urls(&items),
            OnlineService::AlternativeTo => rcu_functions::tools::online_search::search_alternativeto_urls(&items),
            OnlineService::GitHub => rcu_functions::tools::online_search::search_github_urls(&items),
            OnlineService::SlantCo => rcu_functions::tools::online_search::search_slantco_urls(&items),
        };
        for url in urls {
            let _ = shell::open_url(&url);
        }
        self.status_override = Some(tr("Opened online search results"));
    }

    // --- Keyboard / frame logic ----------------------------------------------

    pub fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        let modal_open = self.dialogs.confirm.is_some()
            || self.dialogs.message.is_some()
            || self.dialogs.path_prompt.is_some()
            || self.dialogs.rename.is_some()
            || self.dialogs.note.is_some()
            || self.dialogs.settings
            || self.dialogs.properties.is_some()
            || self.dialogs.first_start
            || self.dialogs.rating
            || self.dialogs.clipboard;

        let (f5, ctrl_o, ctrl_f, f3, delete, ctrl_c, alt_enter, ctrl_b, ctrl_r, ctrl_p, ctrl_shift_delete) =
            ctx.input(|i| {
                let ctrl = i.modifiers.ctrl;
                let alt = i.modifiers.alt;
                let shift = i.modifiers.shift;
                (
                    i.key_pressed(egui::Key::F5),
                    ctrl && i.key_pressed(egui::Key::O),
                    ctrl && i.key_pressed(egui::Key::F),
                    i.key_pressed(egui::Key::F3),
                    i.key_pressed(egui::Key::Delete),
                    ctrl && i.key_pressed(egui::Key::C),
                    alt && i.key_pressed(egui::Key::Enter),
                    ctrl && i.key_pressed(egui::Key::B),
                    ctrl && i.key_pressed(egui::Key::R),
                    ctrl && i.key_pressed(egui::Key::P),
                    ctrl && shift && i.key_pressed(egui::Key::Delete),
                )
            });

        if modal_open {
            return;
        }
        let typing = ctx.memory(|m| m.focused()).is_some();

        if f3 || ctrl_f {
            self.focus_search = true;
            self.repaint();
        }
        if f5 {
            self.start_scan();
        }
        if ctrl_o {
            let title = tr("Load uninstaller list");
            let hint = tr("Path to .bcul uninstaller list");
            self.open_path_prompt(PathPurpose::OpenList, &title, &hint, "");
        }
        if ctrl_p {
            self.open_settings();
        }
        if ctrl_shift_delete {
            self.request_uninstall(false, true);
        } else if delete && !typing {
            if ctx.input(|i| i.modifiers.ctrl) {
                self.request_uninstall(true, false);
            } else {
                self.request_uninstall(false, false);
            }
        }
        if ctrl_c && !typing {
            self.copy_full_information();
        }
        if ctrl_b && !typing {
            let base = if self.last_export_dir.is_empty() {
                default_data_dir().to_string_lossy().to_string()
            } else {
                self.last_export_dir.clone()
            };
            let path = Path::new(&base)
                .join(format!("RustyCrapUninstaller-backup-{}.reg", std::process::id()))
                .to_string_lossy()
                .to_string();
            let title = tr("Create registry backup");
            let hint = tr("Path to .reg file");
            self.open_path_prompt(PathPurpose::BackupRegistry, &title, &hint, &path);
        }
        if ctrl_r && !typing {
            for entry in self.selected_entries() {
                if let Some(path) = entry.registry_path.as_deref() {
                    let _ = shell::open_regedit(path);
                }
            }
        }
        if alt_enter && !typing {
            if let Some(entry) = self.target_entries().into_iter().next() {
                self.open_properties(entry.instance_id);
            }
        }
        if !typing {
            let typed: String = ctx.input(|i| {
                i.events
                    .iter()
                    .filter_map(|ev| match ev {
                        egui::Event::Text(t) if !t.is_empty() && t.chars().all(|c| c.is_alphanumeric()) => Some(t.clone()),
                        _ => None,
                    })
                    .collect()
            });
            if !typed.is_empty() {
                let ls = self.settings.list_settings();
                let index_map: Vec<usize> = self.visible.clone();
                let _ = ls;
                if let Some(index) = application_list::select_item_from_keystroke(&self.entries, &index_map, &typed) {
                    self.selected.clear();
                    self.selected.insert(self.entries[index].instance_id);
                    self.selection_anchor = self.visible.iter().position(|&i| i == index);
                    self.repaint();
                }
            }
        }
    }

    pub fn cleanup_on_exit(&mut self) {
        if self.settings.misc_first_run == self.dialogs.first_start && self.dialogs.first_start {
            // first run dialog still open, treat as dismissed and keep defaults saved.
            self.settings.misc_first_run = false;
        }
        self.settings.save();
        rcu_functions::tools::system_restore::cancel_sys_restore();
        self.save_caches();
    }
}

impl BcuApp {
    pub fn default_data_dir_string(&self) -> String {
        self.data_dir.to_string_lossy().to_string()
    }

    pub fn default_file_stem(&self, ext: &str) -> String {
        let base = if self.last_export_dir.is_empty() {
            default_data_dir().to_string_lossy().to_string()
        } else {
            self.last_export_dir.clone()
        };
        Path::new(&base)
            .join(format!("RustyCrapUninstaller-export.{ext}"))
            .to_string_lossy()
            .to_string()
    }

    pub fn select_range_to(&mut self, entry_index: usize) {
        let Some(anchor) = self.selection_anchor else {
            self.selected.clear();
            self.selected.insert(self.entries[entry_index].instance_id);
            self.selection_anchor = self.visible.iter().position(|&i| i == entry_index);
            return;
        };
        let Some(target_pos) = self.visible.iter().position(|&i| i == entry_index) else {
            return;
        };
        let (start, end) = if anchor <= target_pos {
            (anchor, target_pos)
        } else {
            (target_pos, anchor)
        };
        self.selected.clear();
        for &idx in &self.visible[start..=end] {
            self.selected.insert(self.entries[idx].instance_id);
        }
    }

    pub fn open_rename_prompt(&mut self) {
        let Some(entry) = self.selected_entries().into_iter().next() else {
            self.message(tr("Rename"), tr("No application selected"));
            return;
        };
        self.dialogs.rename = Some(TextPrompt {
            id: entry.instance_id,
            title: tr("Rename application"),
            text: entry.display_name(),
            kind: TextPromptKind::Rename,
        });
    }

    pub fn open_note_prompt(&mut self) {
        let Some(entry) = self.selected_entries().into_iter().next() else {
            self.message(tr("Custom note"), tr("No application selected"));
            return;
        };
        self.dialogs.note = Some(TextPrompt {
            id: entry.instance_id,
            title: tr("Edit custom note"),
            text: entry.custom_note(),
            kind: TextPromptKind::Note,
        });
    }

    pub fn apply_text_prompt(&mut self, kind: TextPromptKind, id: u64, text: &str) {
        match kind {
            TextPromptKind::Rename => {
                let Some(entry) = self.entry_by_id(id).cloned() else {
                    return;
                };
                if uninstaller::rename(&entry, text) {
                    if let Some(e) = self.entry_by_id_mut(id) {
                        e.set_display_name(Some(text));
                    }
                    self.status_override = Some(tr("Application renamed"));
                    self.rebuild_visible();
                } else {
                    self.message(tr("Rename failed"), tr("Could not rename the application in the registry"));
                }
            }
            TextPromptKind::Note => {
                if let Some(entry) = self.entry_by_id_mut(id) {
                    entry.set_custom_note(if text.is_empty() { None } else { Some(text) });
                }
                self.rebuild_visible();
            }
        }
    }

    pub fn uninstall_using_msi_selected(&mut self) {
        let entries = self.selected_entries();
        if entries.is_empty() {
            self.message(tr("Uninstall using MSI"), tr("No applications selected"));
            return;
        }
        let simulate = self.settings.advanced_simulate;
        let tx_results = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let tx_results_clone = tx_results.clone();
        std::thread::spawn(move || {
            for entry in entries {
                let name = entry.display_name();
                match uninstaller::manager::uninstall_using_msi(
                    &entry,
                    uninstaller::MsiUninstallModes::Uninstall,
                    simulate,
                ) {
                    Ok(code) if code >= 0 => {}
                    Ok(_) => tx_results_clone
                        .lock()
                        .unwrap()
                        .push(format!("{name}: MSI uninstall is unavailable")),
                    Err(e) => tx_results_clone
                        .lock()
                        .unwrap()
                        .push(format!("{name}: {e}")),
                }
            }
        });
        self.status_override = Some(tr("Running MSI uninstall"));
    }

    pub fn modify_selected(&mut self) {
        let entries = self.selected_entries();
        if entries.is_empty() {
            self.message(tr("Modify"), tr("No applications selected"));
            return;
        }
        let simulate = self.settings.advanced_simulate;
        let mut errors = Vec::new();
        for entry in entries {
            match uninstaller::manager::modify(&entry, simulate) {
                Ok(_) => {}
                Err(e) => errors.push(format!("{}: {e}", entry.display_name())),
            }
        }
        if !errors.is_empty() {
            self.message(tr("Modify failed"), errors.join("\n"));
        }
    }

    pub fn run_selected_uninstaller_manually(&mut self) {
        let entries = self.selected_entries();
        if entries.is_empty() {
            self.message(tr("Run uninstaller"), tr("No applications selected"));
            return;
        }
        let simulate = self.settings.advanced_simulate;
        for entry in entries {
            match uninstaller::manager::run_uninstaller_with(&entry, false, simulate, true) {
                Ok(_) => {}
                Err(e) => self.message(tr("Run uninstaller failed"), e.to_string()),
            }
        }
    }

    pub fn open_selected_file_location(&mut self) {
        for entry in self.selected_entries() {
            if let Some(file) = entry.uninstaller_full_filename() {
                if let Some(parent) = Path::new(&file).parent() {
                    let _ = shell::open_folder(&parent.to_string_lossy());
                    return;
                }
            }
        }
        self.message(tr("Open file location"), tr("No uninstaller location available"));
    }

    pub fn open_selected_uninstaller_file(&mut self) {
        for entry in self.selected_entries() {
            if let Some(file) = entry.uninstaller_full_filename() {
                if Path::new(&file).is_file() {
                    if shell::open_file(&file) {
                        return;
                    }
                }
            }
        }
        self.message(tr("Open uninstaller file"), tr("No uninstaller file available"));
    }

    pub fn open_selected_install_location(&mut self) {
        for entry in self.selected_entries() {
            if let Some(loc) = entry.install_location() {
                if !loc.is_empty() && Path::new(&loc).exists() {
                    let _ = shell::open_folder(&loc);
                    return;
                }
            }
        }
        self.message(tr("Open install location"), tr("No install location available"));
    }

    pub fn open_selected_about_page(&mut self) {
        for entry in self.selected_entries() {
            if let Some(uri) = entry.get_about_uri() {
                let _ = shell::open_url(&uri);
                return;
            }
        }
        self.message(tr("Open about page"), tr("No about URL available"));
    }

    pub fn open_selected_in_regedit(&mut self) {
        for entry in self.selected_entries() {
            if let Some(path) = entry.registry_path.as_deref() {
                let _ = shell::open_regedit(path);
            }
        }
    }

    pub fn open_registry_backup_prompt(&mut self) {
        let base = if self.last_export_dir.is_empty() {
            default_data_dir().to_string_lossy().to_string()
        } else {
            self.last_export_dir.clone()
        };
        let path = Path::new(&base)
            .join(format!("RustyCrapUninstaller-backup-{}.reg", std::process::id()))
            .to_string_lossy()
            .to_string();
        let title = tr("Create registry backup");
        let hint = tr("Path to .reg file");
        self.open_path_prompt(PathPurpose::BackupRegistry, &title, &hint, &path);
    }

    pub fn run_dism(&mut self, args: &str) {
        let arg_list: Vec<&str> = args.split_whitespace().collect();
        match std::process::Command::new("dism.exe").args(&arg_list).spawn() {
            Ok(_) => self.status_override = Some(tr("Started DISM")),
            Err(e) => self.message(tr("DISM"), e.to_string()),
        }
    }

    pub fn run_disk_cleanup(&mut self) {
        match std::process::Command::new("cleanmgr.exe").spawn() {
            Ok(_) => self.status_override = Some(tr("Started disk cleanup")),
            Err(e) => self.message(tr("Disk cleanup"), e.to_string()),
        }
    }

    pub fn clear_rating_uploads(&mut self) {
        if let Some(w) = self.ratings.as_mut() {
            let _ = w.manager.serialize_cache(&self.data_dir);
        }
        self.status_override = Some(tr("Rating cache saved"));
    }

    pub fn request_delete_install_folders(&mut self) {
        let entries = self.selected_entries();
        let ids: Vec<u64> = entries.iter().map(|e| e.instance_id).collect();
        let valid: Vec<String> = entries
            .iter()
            .filter_map(|e| e.install_location())
            .filter(|p| !p.is_empty() && Path::new(p).is_dir())
            .map(|p| p.to_string())
            .collect();
        if valid.is_empty() {
            self.message(tr("Delete application folders"), tr("No install folders available"));
            return;
        }
        let count = valid.len().to_string();
        self.confirm(
            tr("Delete application folders"),
            tr_args(
                "Delete the install folders of {count} application(s)? This removes the files on disk.",
                &[("count", &count)],
            ),
            tr("Delete"),
            ConfirmAction::DeleteFolders { ids },
        );
    }

    pub fn delete_selected_install_folders(&mut self, ids: Vec<u64>) {
        let set: HashSet<u64> = ids.into_iter().collect();
        let mut errors = Vec::new();
        for entry in self.entries.iter().filter(|e| set.contains(&e.instance_id)) {
            if let Some(loc) = entry.install_location() {
                let loc = loc.to_string();
                let path = Path::new(&loc);
                if path.is_dir() {
                    if let Err(e) = std::fs::remove_dir_all(path) {
                        errors.push(format!("{}: {e}", entry.display_name()));
                    }
                }
            }
        }
        if errors.is_empty() {
            self.status_override = Some(tr("Application folders removed"));
        } else {
            self.message(tr("Delete application folders"), errors.join("\n"));
        }
    }
}

impl eframe::App for BcuApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Scan progress
        let mut scan_msgs = Vec::new();
        if let Some(rx) = &self.scan_rx {
            while let Ok(m) = rx.try_recv() {
                scan_msgs.push(m);
            }
        }
        for msg in scan_msgs {
            match msg {
                ScanMsg::Progress { value, max, message } => {
                    if max > 0 {
                        self.scan_progress = (value as f32 / max as f32).clamp(0.0, 1.0);
                    }
                    if !message.is_empty() {
                        self.scan_message = message;
                    }
                }
                ScanMsg::Done { entries, startup } => {
                    self.scan_rx = None;
                    self.scanning = false;
                    self.scan_progress = 0.0;
                    self.status_override = None;
                    self.apply_scan_done(entries, startup);
                }
                ScanMsg::Failed(e) => {
                    self.scan_rx = None;
                    self.scanning = false;
                    self.status_override = None;
                    self.message(tr("Refresh failed"), e);
                }
            }
        }
        if self.scanning {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        self.drain_junk();
        self.drain_startup();
        self.drain_update();
        self.poll_uninstall();
        self.handle_shortcuts(ctx);
        if self.exit_requested_once(ctx) {
            // window close requested: settings are saved in on_exit.
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        crate::ui::main_window::show(self, ui);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.cleanup_on_exit();
    }
}

impl BcuApp {
    fn exit_requested_once(&mut self, ctx: &egui::Context) -> bool {
        let requested = ctx.input(|i| i.viewport().close_requested());
        if requested && !self.exiting {
            self.exiting = true;
            self.settings.save();
            self.save_caches();
        }
        requested
    }
}

// ---------------------------------------------------------------------------
// Free helpers
// ---------------------------------------------------------------------------

pub fn argb_to_color(argb: u32) -> egui::Color32 {
    let a = ((argb >> 24) & 0xff) as u8;
    let r = ((argb >> 16) & 0xff) as u8;
    let g = ((argb >> 8) & 0xff) as u8;
    let b = (argb & 0xff) as u8;
    egui::Color32::from_rgba_unmultiplied(r, g, b, a)
}

fn copy_dir_contents(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir_contents(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

/// Moves the old `BCUninstaller` data directory into `RustyCrapUninstaller`
/// once, when the new directory is missing or empty. The legacy directory is
/// kept intact.
fn migrate_legacy_data_dir(new_dir: &Path, legacy_dir: &Path) {
    let target_empty = match std::fs::read_dir(new_dir) {
        Ok(mut entries) => entries.next().is_none(),
        Err(_) => true,
    };
    if target_empty && legacy_dir.is_dir() {
        let _ = copy_dir_contents(legacy_dir, new_dir);
    }
}

pub fn default_data_dir() -> PathBuf {
    if let Ok(appdata) = std::env::var("APPDATA") {
        let base = PathBuf::from(appdata);
        let p = base.join("RustyCrapUninstaller");
        migrate_legacy_data_dir(&p, &base.join("BCUninstaller"));
        if std::fs::create_dir_all(&p).is_ok() {
            return p;
        }
    }
    std::env::temp_dir().join("RustyCrapUninstaller")
}

fn group_key(entry: &ApplicationUninstallerEntry, column: Column) -> Option<String> {
    use application_list as al;
    let key = match column {
        Column::Name => al::first_char_group_key(entry),
        Column::Publisher => al::column_publisher_group_key(entry),
        Column::Version => al::display_version_group_key(entry),
        Column::Size => al::size_group_key_to_title(al::column_size_group_key(entry)),
        Column::UninstallString => al::column_uninstall_string_group_key(entry),
        Column::AboutUrl => al::column_about_group_key(entry),
        Column::InstallSource => al::column_install_source_group_key(entry),
        Column::InstallLocation => al::column_install_location_group_key(entry),
        Column::ProductCode => al::column_guid_group_key(entry),
        Column::QuietUninstallString => al::column_quiet_uninstall_string_group_key(entry),
        _ => return None,
    };
    Some(key)
}

fn junk_order(junk: &dyn IJunkResult) -> (u8, String) {
    let name = std::any::type_name_of_val(junk);
    let simple = name.rsplit("::").next().unwrap_or(name).to_string();
    let rank = if simple == "RunProcessJunk" {
        0
    } else if simple == "StartupJunkNode" {
        1
    } else {
        2
    };
    (rank, junk.get_display_name())
}

fn sort_key(entry: &ApplicationUninstallerEntry, column: Column, app: &BcuApp) -> (i64, String) {
    match column {
        Column::Name => (0, entry.display_name().to_lowercase()),
        Column::CustomNote => (0, entry.custom_note().to_lowercase()),
        Column::Publisher => (0, entry.publisher.clone().unwrap_or_default().to_lowercase()),
        Column::Certificate => (0, app.cell_text(entry, column).to_lowercase()),
        Column::UserRating => (0, app.rating_text(entry).to_lowercase()),
        Column::Version => (0, entry.display_version.clone().unwrap_or_default().to_lowercase()),
        Column::InstallDate => (entry.install_date.ticks(), String::new()),
        Column::Size => (entry.estimated_size.get_kb_size(false), String::new()),
        Column::Startup => (i64::from(entry.has_startups()), String::new()),
        Column::Bit64 => (0, format!("{:?}", entry.is64_bit).to_lowercase()),
        Column::UninstallString => (0, app.cell_text(entry, column).to_lowercase()),
        Column::AboutUrl => (0, entry.about_url.clone().unwrap_or_default().to_lowercase()),
        Column::InstallSource => (0, entry.install_source().unwrap_or_default().to_lowercase()),
        Column::InstallLocation => (0, entry.install_location().unwrap_or_default().to_lowercase()),
        Column::UninstallerKind => (0, entry.uninstaller_kind.as_str().to_lowercase()),
        Column::SystemComponent => (i64::from(entry.system_component), String::new()),
        Column::Protected => (i64::from(entry.is_protected), String::new()),
        Column::Integrity => (0, app.cell_text(entry, column).to_lowercase()),
        Column::RegistryKey => (0, entry.registry_path.clone().unwrap_or_default().to_lowercase()),
        Column::ProductCode => (0, app.cell_text(entry, column).to_lowercase()),
        Column::QuietUninstallString => (0, app.cell_text(entry, column).to_lowercase()),
    }
}

/// Whether the double-click action opens properties, uninstalls, or does nothing.
pub fn double_click_action(settings: &Settings) -> DoubleClickAction {
    settings.uninstaller_list_double_click_action
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_app() -> BcuApp {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx, crate::settings::WindowTheme::Dark);
        BcuApp {
            ctx,
            settings: Settings::default(),
            entries: Vec::new(),
            visible: Vec::new(),
            rows: Vec::new(),
            selected: HashSet::new(),
            checked: HashSet::new(),
            selection_anchor: None,
            filtering: FilteringState::default(),
            active_quick_filter: None,
            advanced_list: None,
            advanced_list_name: None,
            advanced_list_dirty: false,
            sort_column: Column::Name,
            sort_order: SortOrder::None,
            tab: MainTab::Apps,
            icons: HashMap::new(),
            startup_entries: Vec::new(),
            startup: StartupState::default(),
            junk: JunkState::default(),
            uninstall: UninstallState::default(),
            post_uninstall: None,
            dialogs: Dialogs::default(),
            ratings: None,
            cert_cache: application_list::CertificateCache::new("test-cache.xml"),
            scan_rx: None,
            update_rx: None,
            scanning: false,
            scan_progress: 0.0,
            scan_message: String::new(),
            update_available: None,
            update_checked: false,
            status_override: None,
            data_dir: PathBuf::from("."),
            last_export_dir: String::new(),
            focus_search: false,
            treemap_cache: None,
            data_generation: 0,
            startup_of_scan: 0,
            exiting: false,
        }
    }

    #[test]
    fn setting_window_theme_updates_legacy_flag_and_style() {
        let _guard = crate::settings::TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!(
            "bcu-window-theme-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        portable_settings_provider::set_app_settings_path_override(Some(
            dir.to_string_lossy().into_owned(),
        ));
        portable_settings_provider::set_application_name_override(Some(
            "bcu_window_theme_test".to_string(),
        ));

        let mut app = test_app();
        app.set_window_theme(crate::settings::WindowTheme::System);
        assert_eq!(app.settings.window_theme, crate::settings::WindowTheme::System);
        assert!(app.settings.window_use_system_theme);
        app.set_window_theme(crate::settings::WindowTheme::Light);
        assert!(!app.settings.window_use_system_theme);
        assert!(!app.ctx.global_style().visuals.dark_mode);
        app.set_window_theme(crate::settings::WindowTheme::Dark);
        assert!(app.ctx.global_style().visuals.dark_mode);

        portable_settings_provider::set_application_name_override(None);
        portable_settings_provider::set_app_settings_path_override(None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn apply_quick_filter_tracks_active_kind_and_count() {
        let mut app = test_app();
        app.entries = vec![
            app_model::entry::ApplicationUninstallerEntry::default(),
            app_model::entry::ApplicationUninstallerEntry::default(),
        ];
        app.entries[0].instance_id = 1;
        app.entries[1].instance_id = 2;
        app.entries[0].system_component = true;
        app.apply_quick_filter(QuickFilter::SystemComponents);
        assert_eq!(app.active_quick_filter, Some(QuickFilter::SystemComponents));
        assert_eq!(app.quick_filter_count(QuickFilter::SystemComponents), 1);
        assert_eq!(app.quick_filter_count(QuickFilter::Everything), 2);
    }

    #[test]
    fn column_round_trip() {
        for (i, c) in Column::ALL.iter().enumerate() {
            assert_eq!(c.index(), i);
            assert_eq!(Column::from_index(i), *c);
        }
        assert_eq!(Column::ALL.len(), 21);
    }

    #[test]
    fn legacy_data_dir_migrates_when_target_is_empty() {
        let root = std::env::temp_dir().join(format!(
            "rcu-data-dir-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let legacy = root.join("BCUninstaller");
        let new_dir = root.join("RustyCrapUninstaller");
        std::fs::create_dir_all(legacy.join("StartupBackups")).unwrap();
        std::fs::write(legacy.join("CustomNotes.xml"), b"notes").unwrap();
        std::fs::write(legacy.join("StartupBackups").join("a.xml"), b"backup").unwrap();

        migrate_legacy_data_dir(&new_dir, &legacy);
        assert_eq!(std::fs::read(new_dir.join("CustomNotes.xml")).unwrap(), b"notes");
        assert_eq!(std::fs::read(new_dir.join("StartupBackups").join("a.xml")).unwrap(), b"backup");

        // A populated target is left untouched.
        std::fs::write(legacy.join("CustomNotes.xml"), b"legacy-updated").unwrap();
        migrate_legacy_data_dir(&new_dir, &legacy);
        assert_eq!(std::fs::read(new_dir.join("CustomNotes.xml")).unwrap(), b"notes");

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn argb_components() {
        let c = argb_to_color(0xff112233);
        assert_eq!(c.r(), 0x11);
        assert_eq!(c.g(), 0x22);
        assert_eq!(c.b(), 0x33);
        assert_eq!(c.a(), 0xff);
    }
}
