//! Port of `MainWindow.cs`: menu strip, toolbar, filter sidebar, application
//! list with grouping and sorting, status bar and the treemap tab.

use eframe::egui;

use crate::app::{
    BcuApp, Column, MainTab, OnlineService, PathPurpose, QuickFilter, RowItem,
};
use crate::i18n::{tr, tr_args, tr_menu};
use crate::settings::{DoubleClickAction, SortOrder, WindowTheme};
use crate::theme::{self, ButtonKind, Palette};

const ROW_HEIGHT: f32 = theme::ROW_HEIGHT;
const HEADER_HEIGHT: f32 = theme::HEADER_HEIGHT;

pub fn show(app: &mut BcuApp, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    let p = theme::current(ui);

    egui::Panel::top("bcu_menu_bar")
        .frame(
            egui::Frame::new()
                .fill(p.panel)
                .inner_margin(egui::Margin::symmetric(8, 2)),
        )
        .show(ui, |ui| {
            egui::MenuBar::new().ui(ui, |ui| menu_bar(app, ui));
        });

    if app.settings.toolbars_show_toolbar {
        egui::Panel::top("bcu_toolbar")
            .frame(
                egui::Frame::new()
                    .fill(p.elevated)
                    .inner_margin(egui::Margin::symmetric(12, 8))
                    .stroke(egui::Stroke::new(1.0, p.border)),
            )
            .show(ui, |ui| toolbar(app, ui));
    }

    if app.tab == MainTab::Apps {
        egui::Panel::left("bcu_filter_sidebar")
            .resizable(true)
            .default_size(250.0)
            .frame(
                egui::Frame::new()
                    .fill(p.panel)
                    .inner_margin(egui::Margin::symmetric(12, 10)),
            )
            .show(ui, |ui| filter_sidebar(app, ui));
    }

    if app.settings.toolbars_show_statusbar {
        egui::Panel::bottom("bcu_status_bar")
            .frame(
                egui::Frame::new()
                    .fill(p.panel)
                    .inner_margin(egui::Margin::symmetric(12, 6)),
            )
            .show(ui, |ui| status_bar(app, ui));
    }

    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(p.background))
        .show(ui, |ui| match app.tab {
            MainTab::Apps => apps_tab(app, ui),
            MainTab::Treemap => crate::ui::treemap::show(app, ui),
        });

    crate::ui::dialogs::show_all(app, &ctx);
    crate::ui::uninstall::show(app, &ctx);
    crate::ui::junk::show(app, &ctx);
    crate::ui::startup::show(app, &ctx);
}

fn menu_bar(app: &mut BcuApp, ui: &mut egui::Ui) {
    let p = theme::current(ui);

    ui.menu_button(tr_menu("&File"), |ui| {
        if ui.button(format!("{}\tF5", tr_menu("&Reload uninstallers"))).clicked() {
            app.start_scan();
            ui.close();
        }
        ui.separator();
        if ui.button(format!("{}\tCtrl+O", tr_menu("&Open Uninstall List..."))).clicked() {
            let title = tr("Load uninstaller list");
            let hint = tr("Path to .bcul uninstaller list");
            app.open_path_prompt(PathPurpose::OpenList, &title, &hint, "");
            ui.close();
        }
        if ui.button(tr("Save uninstaller list...")).clicked() {
            let base = app.default_file_stem("bcul");
            let title = tr("Save uninstaller list");
            let hint = tr("Path to .bcul uninstaller list");
            app.open_path_prompt(PathPurpose::SaveList, &title, &hint, &base);
            ui.close();
        }
        ui.separator();
        if ui.button(tr("Export selected to XML...")).clicked() {
            let base = app.default_file_stem("xml");
            let title = tr("Export applications");
            let hint = tr("Path to .xml file");
            app.open_path_prompt(PathPurpose::ExportXml, &title, &hint, &base);
            ui.close();
        }
        if ui.button(tr("Export selected to JSON...")).clicked() {
            let base = app.default_file_stem("json");
            let title = tr("Export applications");
            let hint = tr("Path to .json file");
            app.open_path_prompt(PathPurpose::ExportJson, &title, &hint, &base);
            ui.close();
        }
        ui.separator();
        if ui.button(tr("Scan a directory...")).clicked() {
            let title = tr("Scan directory");
            let hint = tr("Path to a folder containing applications");
            app.open_path_prompt(PathPurpose::ScanDirectory, &title, &hint, "");
            ui.close();
        }
        ui.separator();
        if ui.button(format!("{}\tCtrl+P", tr_menu("&Settings"))).clicked() {
            app.open_settings();
            ui.close();
        }
        if ui.button(tr_menu("E&xit")).clicked() {
            ui.close();
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
    });

    ui.menu_button(tr("Edit"), |ui| {
        if ui.button(tr("Select all")).clicked() {
            app.select_all();
            ui.close();
        }
        if ui.button(tr("Deselect all")).clicked() {
            app.deselect_all();
            ui.close();
        }
        if ui.button(tr("Invert selection")).clicked() {
            app.invert_selection();
            ui.close();
        }
        ui.separator();
        if ui.button(format!("{}\tCtrl+C", tr_menu("&Full information"))).clicked() {
            app.copy_full_information();
            ui.close();
        }
        if ui.button(tr_menu("&Copy to Clipboard...")).clicked() {
            app.dialogs.clipboard = true;
            ui.close();
        }
        ui.separator();
        if ui.button(tr_menu("&Rename...")).clicked() {
            app.open_rename_prompt();
            ui.close();
        }
        if ui.button(tr("Edit custom note...")).clicked() {
            app.open_note_prompt();
            ui.close();
        }
    });

    ui.menu_button(tr_menu("&View"), |ui| {
        ui.selectable_value(&mut app.tab, MainTab::Apps, tr("Applications"));
        ui.selectable_value(&mut app.tab, MainTab::Treemap, tr("Treemap"));
        ui.separator();
        for (label, kind) in [
            ("&Everything", QuickFilter::Everything),
            ("Only &basic applications", QuickFilter::Basic),
            ("&Default filters", QuickFilter::Advanced),
            ("Only system components", QuickFilter::SystemComponents),
            ("Only started automatically", QuickFilter::AutomaticallyStarted),
            ("Only web browsers", QuickFilter::WebBrowsers),
            ("View Tweaks", QuickFilter::Tweaks),
        ] {
            if ui.button(tr_menu(label)).clicked() {
                app.apply_quick_filter(kind);
                ui.close();
            }
        }
        ui.separator();
        ui.checkbox(&mut app.settings.uninstaller_list_use_groups, tr("Show items in groups"));
        ui.checkbox(&mut app.settings.uninstaller_list_use_checkboxes, tr("Select using checkboxes"));
        ui.checkbox(&mut app.settings.uninstaller_list_show_legend, tr("Show color legend"));
        ui.separator();
        let dark = app.settings.window_theme == WindowTheme::Dark;
        let label = if dark {
            tr("Switch to light mode")
        } else {
            tr("Switch to dark mode")
        };
        if ui.button(label).clicked() {
            let next = if dark {
                WindowTheme::Light
            } else {
                WindowTheme::Dark
            };
            app.set_window_theme(next);
            ui.close();
        }
    });

    ui.menu_button(tr_menu("&Uninstall"), |ui| {
        let count = app.target_ids().len();
        let count_s = count.to_string();
        let label = tr_args("Uninstall selected ({count})", &[("count", &count_s)]);
        if ui.button(format!("{label}\tDel")).clicked() {
            app.request_uninstall(false, false);
            ui.close();
        }
        let label = tr_args("Quiet uninstall selected ({count})", &[("count", &count_s)]);
        if ui.button(format!("{label}\tCtrl+Del")).clicked() {
            app.request_uninstall(true, false);
            ui.close();
        }
        if ui.button(format!("{}\tCtrl+Shift+Del", tr_menu("Uninstall &manually"))).clicked() {
            app.request_uninstall(false, true);
            ui.close();
        }
        ui.separator();
        if ui.button(tr_menu("Uninstall using &MsiExec...")).clicked() {
            app.uninstall_using_msi_selected();
            ui.close();
        }
        if ui.button(tr_menu("Modify")).clicked() {
            app.modify_selected();
            ui.close();
        }
    });

    ui.menu_button(tr_menu("&Tools"), |ui| {
        if ui.button(tr("Leftover removal...")).clicked() {
            app.start_junk_scan(false);
            ui.close();
        }
        if ui.button(tr("Program files leftovers...")).clicked() {
            app.start_junk_scan(true);
            ui.close();
        }
        if ui.button(tr("Open Startup Manager")).clicked() {
            app.open_startup_manager(true);
            ui.close();
        }
        ui.separator();
        if ui.button(format!("{}\tCtrl+B", tr_menu("Create &backup..."))).clicked() {
            app.open_registry_backup_prompt();
            ui.close();
        }
        if ui.button(format!("{}\tCtrl+R", tr_menu("&Open key in Regedit"))).clicked() {
            app.open_selected_in_regedit();
            ui.close();
        }
        if ui.button(tr_menu("&Delete registry key")).clicked() {
            app.request_delete_registry_keys();
            ui.close();
        }
        ui.separator();
        ui.menu_button(tr_menu("&Search online"), |ui| {
            for (label, svc) in [
                ("Google", OnlineService::Google),
                ("FileHippo.com", OnlineService::FileHippo),
                ("SourceForge.net", OnlineService::SourceForge),
                ("FossHub.com", OnlineService::FossHub),
                ("AlternativeTo", OnlineService::AlternativeTo),
                ("GitHub.com", OnlineService::GitHub),
                ("Slant.co", OnlineService::SlantCo),
            ] {
                if ui.button(label).clicked() {
                    app.open_online_search(svc);
                    ui.close();
                }
            }
        });
        ui.menu_button(tr("Rate..."), |ui| {
            for (label, value) in [("Good", 10), ("Neutral", 0), ("Bad", -10)] {
                if ui.button(tr(label)).clicked() {
                    app.apply_rating(value);
                    ui.close();
                }
            }
            if ui.button(tr("Clear pending uploads")).clicked() {
                app.clear_rating_uploads();
                ui.close();
            }
        });
        if ui.button(tr("Clear all ratings...")).clicked() {
            let title = tr("Clear ratings");
            let text = tr("Clear all local ratings from every application?");
            app.confirm(&title, &text, &title, crate::app::ConfirmAction::ClearRatings);
            ui.close();
        }
        if ui.button(tr("Open console in data folder")).clicked() {
            let _ = crate::shell::open_console_at(&app.default_data_dir_string());
            ui.close();
        }
        if ui.button(tr("Restart as administrator")).clicked() {
            if !crate::shell::is_admin() {
                let _ = crate::shell::relaunch_elevated(&std::env::args().skip(1).collect::<Vec<_>>());
            }
            ui.close();
        }
        ui.separator();
        if ui.button(tr_menu("&Uninstaller location")).clicked() {
            app.open_selected_file_location();
            ui.close();
        }
        if ui.button(tr_menu("&Install location")).clicked() {
            app.open_selected_install_location();
            ui.close();
        }
        if ui.button(tr("Open uninstaller file")).clicked() {
            app.open_selected_uninstaller_file();
            ui.close();
        }
        if ui.button(tr_menu("Open &Web Page")).clicked() {
            app.open_selected_about_page();
            ui.close();
        }
        if ui.button(tr("Run uninstaller now")).clicked() {
            app.run_selected_uninstaller_manually();
            ui.close();
        }
        ui.separator();
        if ui.button(tr("Install .NET v3.5 (add feature)")).clicked() {
            app.run_dism("/Online /Enable-Feature /FeatureName:NetFx3 /All");
            ui.close();
        }
        if ui.button(tr("Start Disk Cleanup")).clicked() {
            app.run_disk_cleanup();
            ui.close();
        }
    });

    ui.menu_button(tr_menu("&Help"), |ui| {
        if ui.button(tr_menu("&About")).clicked() {
            app.dialogs.about = true;
            ui.close();
        }
        if ui.button(tr("Show color legend")).clicked() {
            app.dialogs.legend = true;
            ui.close();
        }
        if ui.button(tr("Check for updates")).clicked() {
            app.start_update_check();
            app.status_override = Some(tr("Searching for updates..."));
            ui.close();
        }
        if ui.button(tr("Submit feedback...")).clicked() {
            app.dialogs.news = true;
            ui.close();
        }
        if ui.button(tr("Open project website")).clicked() {
            let _ = crate::shell::open_url("https://bcuninstaller.com");
            ui.close();
        }
    });

    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if app.scanning {
            ui.add(
                egui::ProgressBar::new(app.scan_progress)
                    .desired_width(160.0)
                    .animate(true)
                    .fill(p.accent),
            );
            ui.label(&app.scan_message);
        } else {
            let count = app.entries.len().to_string();
            ui.label(tr("{0} applications").replace("{0}", &count));
        }
    });
}

fn measure_button_width(ui: &egui::Ui, text: &str) -> f32 {
    let font = ui
        .style()
        .text_styles
        .get(&egui::TextStyle::Button)
        .cloned()
        .unwrap_or_else(|| egui::FontId::proportional(13.5));
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font, egui::Color32::WHITE);
    galley.size().x + ui.spacing().button_padding.x * 2.0 + 4.0
}

fn toolbar(app: &mut BcuApp, ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        let right_texts = [
            tr("Settings"),
            tr("Startup"),
            tr("Junk"),
            tr("Properties"),
            tr("Uninstall quietly"),
            tr("Uninstall"),
        ];
        let spacing = ui.spacing().item_spacing.x;
        let right_w = right_texts
            .iter()
            .map(|t| measure_button_width(ui, t))
            .sum::<f32>()
            + spacing * 7.0
            + 16.0;
        let combo_w = 160.0;
        let search_w =
            (ui.available_width() - right_w - combo_w - spacing * 3.0).clamp(140.0, 560.0);

        let edit = egui::TextEdit::singleline(&mut app.filtering.condition.filter_text)
            .hint_text(tr("Filter"))
            .char_limit(120)
            .desired_width(search_w);
        let resp = ui.add(edit);
        if app.focus_search {
            resp.request_focus();
            app.focus_search = false;
        }
        if resp.changed() {
            app.advanced_list = None;
            app.active_quick_filter = None;
            app.rebuild_visible();
        }
        if !app.filtering.condition.filter_text.is_empty()
            && theme::button(ui, ButtonKind::Ghost, true, tr("Clear")).clicked()
        {
            let c = &mut app.filtering.condition;
            c.filter_text.clear();
            c.comparison_method = app_model::lists::ComparisonMethod::Any;
            c.set_target_property_id("");
            c.invert_results = false;
            app.active_quick_filter = None;
            app.rebuild_visible();
        }

        let preset_label = match &app.advanced_list_name {
            Some(name) => tr_args("List: {name}", &[("name", name)]),
            None => tr("Filter preset"),
        };
        egui::ComboBox::from_id_salt("preset_combo")
            .selected_text(preset_label)
            .width(combo_w)
            .show_ui(ui, |ui| {
                if ui.selectable_label(app.advanced_list.is_none(), tr_menu("&Quick filters")).clicked() {
                    app.advanced_list = None;
                    app.advanced_list_name = None;
                    app.rebuild_visible();
                    ui.close();
                }
                ui.separator();
                for (label, kind) in [
                    ("&Everything", QuickFilter::Everything),
                    ("Only &basic applications", QuickFilter::Basic),
                    ("&Default filters", QuickFilter::Advanced),
                    ("Only system components", QuickFilter::SystemComponents),
                    ("Only started automatically", QuickFilter::AutomaticallyStarted),
                    ("Only web browsers", QuickFilter::WebBrowsers),
                    ("View Tweaks", QuickFilter::Tweaks),
                ] {
                    if ui.button(tr_menu(label)).clicked() {
                        app.apply_quick_filter(kind);
                        ui.close();
                    }
                }
            });

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if theme::button(ui, ButtonKind::Ghost, true, tr("Settings")).clicked() {
                app.open_settings();
            }
            if theme::button(ui, ButtonKind::Ghost, true, tr("Startup")).clicked() {
                app.open_startup_manager(true);
            }
            if theme::button(ui, ButtonKind::Ghost, true, tr("Junk")).clicked() {
                app.start_junk_scan(false);
            }
            ui.separator();
            let selected = app.target_ids().len();
            if theme::button(ui, ButtonKind::Ghost, selected > 0, tr("Properties")).clicked() {
                if let Some(entry) = app.target_entries().into_iter().next() {
                    app.open_properties(entry.instance_id);
                }
            }
            if theme::button(ui, ButtonKind::Secondary, selected > 0, tr("Uninstall quietly")).clicked() {
                app.request_uninstall(true, false);
            }
            if theme::button(ui, ButtonKind::Primary, selected > 0, tr("Uninstall")).clicked() {
                app.request_uninstall(false, false);
            }
        });
    });
}

fn filter_sidebar(app: &mut BcuApp, ui: &mut egui::Ui) {
    egui::ScrollArea::vertical()
        .id_salt("sidebar_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let p = theme::current(ui);

            egui::CollapsingHeader::new(egui::RichText::new(tr_menu("&Quick filters")).strong())
                .default_open(true)
                .show(ui, |ui| {
                    for (label, kind) in [
                        ("&Everything", QuickFilter::Everything),
                        ("Only &basic applications", QuickFilter::Basic),
                        ("&Default filters", QuickFilter::Advanced),
                        ("Only system components", QuickFilter::SystemComponents),
                        ("Only started automatically", QuickFilter::AutomaticallyStarted),
                        ("Only web browsers", QuickFilter::WebBrowsers),
                        ("View Tweaks", QuickFilter::Tweaks),
                        ("View Updates", QuickFilter::Updates),
                        ("Show protected items", QuickFilter::Protected),
                        ("View Invalid", QuickFilter::Invalid),
                        ("View Unregistered", QuickFilter::Orphans),
                    ] {
                        let active = app.active_quick_filter == Some(kind);
                        let text = format!(
                            "{}  ({})",
                            tr_menu(label),
                            app.quick_filter_count(kind)
                        );
                        let (rect, resp) = ui.allocate_exact_size(
                            egui::vec2(ui.available_width(), 26.0),
                            egui::Sense::click(),
                        );
                        let fill = if active {
                            p.selection
                        } else if resp.hovered() {
                            p.row_hover
                        } else {
                            egui::Color32::TRANSPARENT
                        };
                        if fill != egui::Color32::TRANSPARENT {
                            ui.painter().rect_filled(
                                rect,
                                egui::CornerRadius::same(theme::RADIUS_CONTROL),
                                fill,
                            );
                        }
                        let color = if active { p.selection_text } else { p.text };
                        ui.painter().text(
                            rect.left_center() + egui::vec2(10.0, 0.0),
                            egui::Align2::LEFT_CENTER,
                            text,
                            egui::FontId::proportional(13.0),
                            color,
                        );
                        if resp.clicked() {
                            app.apply_quick_filter(kind);
                        }
                    }
                });

            egui::CollapsingHeader::new(egui::RichText::new(tr("Filtering")).strong())
                .default_open(true)
                .show(ui, |ui| {
                    let mut changed = false;
                    changed |= ui
                        .checkbox(&mut app.settings.filter_hide_microsoft, tr("Hide published by Microsoft"))
                        .changed();
                    changed |= ui
                        .checkbox(&mut app.settings.filter_show_system_components, tr("Show system components"))
                        .changed();
                    changed |= ui
                        .checkbox(&mut app.settings.filter_show_store_apps, tr("Show Windows Store apps"))
                        .changed();
                    changed |= ui
                        .checkbox(&mut app.settings.filter_show_win_features, tr("Show Windows features"))
                        .changed();
                    changed |= ui
                        .checkbox(&mut app.settings.filter_show_updates, tr("Show updates"))
                        .changed();
                    changed |= ui
                        .checkbox(&mut app.settings.filter_show_protected, tr("Show protected items"))
                        .changed();
                    changed |= ui
                        .checkbox(&mut app.settings.filter_show_tweaks, tr("Show tweaks"))
                        .changed();
                    if changed {
                        app.active_quick_filter = None;
                        app.rebuild_visible();
                    }
                });

            egui::CollapsingHeader::new(egui::RichText::new(tr("Advanced...")).strong())
                .default_open(true)
                .show(ui, |ui| {
                    let mut changed = false;
                    changed |= ui
                        .checkbox(&mut app.settings.advanced_display_orphans, tr("Show unregistered applications"))
                        .changed();
                    changed |= ui
                        .checkbox(&mut app.settings.advanced_test_invalid, tr("Highlight missing uninstallers"))
                        .changed();
                    changed |= ui
                        .checkbox(&mut app.settings.advanced_test_certificates, tr("Highlight certified uninstallers"))
                        .changed();
                    changed |= ui
                        .checkbox(&mut app.settings.advanced_highlight_special, tr("Highlight special uninstallers"))
                        .changed();
                    changed |= ui
                        .checkbox(&mut app.settings.misc_colorblind, tr("Color-blind mode"))
                        .changed();
                    if changed {
                        app.active_quick_filter = None;
                        app.rebuild_visible();
                    }
                });

            egui::CollapsingHeader::new(egui::RichText::new(tr("Selection")).strong())
                .default_open(true)
                .show(ui, |ui| {
                    ui.checkbox(
                        &mut app.settings.uninstaller_list_use_checkboxes,
                        tr("Select using checkboxes"),
                    );
                    ui.checkbox(&mut app.settings.uninstaller_list_use_groups, tr("Show items in groups"));
                });

            if app.advanced_list.is_some() {
                ui.separator();
                theme::section_header(ui, &tr("Active list"));
                ui.label(app.advanced_list_name.clone().unwrap_or_default());
                if ui.button(tr("Unload list")).clicked() {
                    app.advanced_list = None;
                    app.advanced_list_name = None;
                    app.rebuild_visible();
                }
            }
        });
}

fn status_bar(app: &mut BcuApp, ui: &mut egui::Ui) {
    let p = theme::current(ui);
    ui.horizontal(|ui| {
        if let Some(msg) = &app.status_override {
            ui.label(msg);
        } else {
            ui.label(egui::RichText::new(app.status_text()).color(p.muted));
        }
        let selected_size = app.selected_size_text();
        if !selected_size.is_empty() {
            let text = tr_args("Selected: {value}", &[("value", &selected_size)]);
            theme::pill(ui, &text);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if app.scanning {
                ui.add(
                    egui::ProgressBar::new(app.scan_progress)
                        .desired_width(180.0)
                        .fill(p.accent),
                );
                ui.label(&app.scan_message);
            } else {
                let shown = app.visible.len().to_string();
                let total = app.entries.len().to_string();
                ui.label(
                    egui::RichText::new(tr_args(
                        "{shown} shown / {total} total",
                        &[("shown", &shown), ("total", &total)],
                    ))
                    .color(p.muted),
                );
            }
        });
    });
}

fn visible_columns(app: &BcuApp) -> Vec<Column> {
    let hidden = app.settings.hidden_columns();
    let cols: Vec<Column> = Column::ALL
        .into_iter()
        .filter(|c| !hidden.contains(&(c.index() as i32)))
        .collect();
    if cols.is_empty() {
        vec![Column::Name]
    } else {
        cols
    }
}

fn leading_width(app: &BcuApp) -> f32 {
    let mut w = 8.0;
    if app.settings.uninstaller_list_use_checkboxes {
        w += 24.0;
    }
    w += 20.0;
    w
}

fn total_width_for(app: &BcuApp, cols: &[Column]) -> f32 {
    cols.iter().map(|c| c.width()).sum::<f32>() + leading_width(app)
}

fn empty_state(ui: &mut egui::Ui, scanning: bool, text: String) {
    let p = theme::current(ui);
    ui.with_layout(
        egui::Layout::centered_and_justified(egui::Direction::TopDown),
        |ui| {
            theme::card(ui, |ui| {
                ui.set_max_width(360.0);
                ui.vertical_centered(|ui| {
                    if scanning {
                        ui.spinner();
                    }
                    ui.label(egui::RichText::new(text).color(p.muted));
                });
            });
        },
    );
}

fn apps_tab(app: &mut BcuApp, ui: &mut egui::Ui) {
    let p = theme::current(ui);
    let cols = visible_columns(app);
    let total_width = total_width_for(app, &cols);

    // Header row
    egui::ScrollArea::horizontal()
        .id_salt("header_scroll")
        .auto_shrink([false, true])
        .show(ui, |ui| {
            let frame = egui::Frame::new()
                .fill(p.elevated)
                .inner_margin(egui::Margin::same(0));
            let header = frame.show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.add_space(leading_width(app));
                    for &column in &cols {
                        let w = column.width();
                        let arrow = if app.sort_column == column {
                            match app.sort_order {
                                SortOrder::Ascending => "▲",
                                SortOrder::Descending => "▼",
                                SortOrder::None => "",
                            }
                        } else {
                            ""
                        };
                        let text = if arrow.is_empty() {
                            column.title()
                        } else {
                            format!("{} {}", column.title(), arrow)
                        };
                        let active = app.sort_column == column;
                        let resp = ui.add_sized(
                            [w, HEADER_HEIGHT],
                            egui::Button::new(
                                egui::RichText::new(text)
                                    .strong()
                                    .size(12.0)
                                    .color(if active { p.accent } else { p.muted }),
                            )
                            .frame(false),
                        );
                        if resp.clicked() {
                            app.toggle_sort(column);
                        }
                        resp.context_menu(|ui| {
                            ui.checkbox(
                                &mut app.settings.uninstaller_list_use_groups,
                                tr("Group by this column"),
                            );
                            if ui.button(tr("Sort ascending")).clicked() {
                                app.set_sort(column, SortOrder::Ascending);
                                ui.close();
                            }
                            if ui.button(tr("Sort descending")).clicked() {
                                app.set_sort(column, SortOrder::Descending);
                                ui.close();
                            }
                            ui.separator();
                            ui.menu_button(tr("Columns"), |ui| {
                                let visible = visible_columns(app);
                                for col in Column::ALL {
                                    let mut shown = visible.contains(&col);
                                    let only_one = shown && visible.len() == 1;
                                    let resp = ui.add_enabled(
                                        !only_one,
                                        egui::Checkbox::new(&mut shown, col.title()),
                                    );
                                    if resp.changed() {
                                        app.settings.set_column_hidden(col.index() as i32, !shown);
                                        app.repaint();
                                    }
                                }
                                ui.separator();
                                if ui.button(tr("Show all columns")).clicked() {
                                    app.settings.uninstaller_list_hidden_columns.clear();
                                    ui.close();
                                }
                            });
                        });
                    }
                });
            });
            ui.painter().hline(
                header.response.rect.x_range(),
                header.response.rect.bottom(),
                egui::Stroke::new(1.0, p.border),
            );
        });

    if app.entries.is_empty() {
        if app.scanning {
            empty_state(ui, true, tr("Populating uninstaller list..."));
        } else {
            empty_state(
                ui,
                false,
                tr(rcu_functions::application_list::SEARCH_NOTHING_FOUND_MESSAGE),
            );
        }
        return;
    }
    if app.visible.is_empty() {
        empty_state(
            ui,
            false,
            tr(rcu_functions::application_list::SEARCH_NOTHING_FOUND_MESSAGE),
        );
        return;
    }

    let rows_len = app.rows.len();

    egui::ScrollArea::both()
        .id_salt("apps_scroll")
        .auto_shrink([false, false])
        .show_rows(ui, ROW_HEIGHT, rows_len, |ui, range| {
            for row_index in range {
                let item = app.rows[row_index].clone();
                match item {
                    RowItem::Group(name) => draw_group_row(ui, &name, total_width),
                    RowItem::Entry(entry_index) => {
                        draw_entry_row(app, ui, entry_index, &cols, total_width)
                    }
                }
            }
        });
}

fn draw_group_row(ui: &mut egui::Ui, name: &str, total_width: f32) {
    let p = theme::current(ui);
    let (rect, _resp) = ui.allocate_exact_size(
        egui::vec2(total_width, ROW_HEIGHT),
        egui::Sense::hover(),
    );
    ui.painter().rect_filled(rect, 0.0, p.elevated);
    ui.painter().hline(
        rect.x_range(),
        rect.bottom(),
        egui::Stroke::new(1.0, p.border),
    );
    ui.painter().text(
        rect.left_center() + egui::vec2(10.0, 0.0),
        egui::Align2::LEFT_CENTER,
        name,
        egui::FontId::proportional(12.5),
        p.text,
    );
}

fn draw_entry_row(
    app: &mut BcuApp,
    ui: &mut egui::Ui,
    entry_index: usize,
    columns: &[Column],
    total_width: f32,
) {
    let p = theme::current(ui);
    app.ensure_icon_texture(entry_index);
    let id = app.entries[entry_index].instance_id;
    let selected = app.selected.contains(&id);
    // Format the visible cells once instead of cloning the whole entry (with
    // its vectors and maps) on every frame this row is on screen.
    let back_color = app.row_back_color(&app.entries[entry_index]);
    let cells: Vec<(f32, String)> = {
        let entry = &app.entries[entry_index];
        columns
            .iter()
            .map(|&column| (column.width(), app.cell_text(entry, column)))
            .collect()
    };

    let (rect, resp) = ui.allocate_exact_size(
        egui::vec2(total_width, ROW_HEIGHT),
        egui::Sense::click(),
    );
    if selected {
        ui.painter().rect_filled(rect, 0.0, p.selection);
        let bar = egui::Rect::from_min_size(rect.min, egui::vec2(3.0, rect.height()));
        ui.painter().rect_filled(bar, 0.0, p.accent);
    } else if resp.hovered() {
        ui.painter().rect_filled(rect, 0.0, p.row_hover);
    } else if let Some(tint) = back_color {
        ui.painter()
            .rect_filled(rect, 0.0, Palette::tint(p.panel, tint, 0.35));
    }

    {
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(rect)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        child.spacing_mut().item_spacing.x = 0.0;
        let text_color = if selected {
            p.selection_text
        } else {
            p.text
        };

        child.add_space(8.0);
        if app.settings.uninstaller_list_use_checkboxes {
            let mut checked = app.checked.contains(&id);
            if child
                .add_sized([24.0, ROW_HEIGHT], egui::Checkbox::without_text(&mut checked))
                .clicked()
            {
                if checked {
                    app.checked.insert(id);
                } else {
                    app.checked.remove(&id);
                }
            }
        }

        if let Some(tex) = app.icons.get(&id) {
            let size = egui::vec2(18.0, 18.0);
            child.add_sized(
                [18.0, ROW_HEIGHT],
                egui::Image::from_texture(egui::load::SizedTexture::new(tex.id(), size))
                    .fit_to_exact_size(size),
            );
            child.add_space(2.0);
        } else {
            child.add_space(20.0);
        }

        for (w, text) in &cells {
            let shown = if text.is_empty() { " " } else { text.as_str() };
            child.add_sized(
                [*w, ROW_HEIGHT],
                egui::Label::new(
                    egui::RichText::new(shown)
                        .size(theme::TABLE_FONT)
                        .color(text_color),
                )
                .selectable(false)
                .wrap_mode(egui::TextWrapMode::Truncate),
            );
        }
    }

    if resp.clicked() {
        let mods = ui.input(|i| i.modifiers);
        if mods.shift {
            app.select_range_to(entry_index);
        } else if mods.ctrl {
            if app.selected.contains(&id) {
                app.selected.remove(&id);
            } else {
                app.selected.insert(id);
            }
            app.selection_anchor = app.visible.iter().position(|&i| i == entry_index);
        } else {
            app.selected.clear();
            app.selected.insert(id);
            app.selection_anchor = app.visible.iter().position(|&i| i == entry_index);
        }
    }
    if resp.double_clicked() {
        match crate::app::double_click_action(&app.settings) {
            DoubleClickAction::OpenProperties => app.open_properties(id),
            DoubleClickAction::Uninstall => {
                app.selected.clear();
                app.selected.insert(id);
                app.request_uninstall(false, false);
            }
            DoubleClickAction::DoNothing => {}
        }
    }
    resp.context_menu(|ui| context_menu(app, ui, id));
}

fn context_menu(app: &mut BcuApp, ui: &mut egui::Ui, id: u64) {
    if !app.selected.contains(&id) {
        app.selected.clear();
        app.selected.insert(id);
    }
    if ui.button(tr_menu("&Uninstall")).clicked() {
        app.request_uninstall(false, false);
        ui.close();
    }
    if ui.button(tr_menu("Uninstall &quietly")).clicked() {
        app.request_uninstall(true, false);
        ui.close();
    }
    if ui.button(tr_menu("Uninstall &manually")).clicked() {
        app.request_uninstall(false, true);
        ui.close();
    }
    if ui.button(tr_menu("Uninstall using &MsiExec...")).clicked() {
        app.uninstall_using_msi_selected();
        ui.close();
    }
    if ui.button(tr_menu("Modify")).clicked() {
        app.modify_selected();
        ui.close();
    }
    ui.separator();
    if ui.button(tr("Run uninstaller now")).clicked() {
        app.run_selected_uninstaller_manually();
        ui.close();
    }
    if ui.button(format!("{}\tAlt+Enter", tr("Properties"))).clicked() {
        app.open_properties(id);
        ui.close();
    }
    if ui.button(tr_menu("&Uninstaller location")).clicked() {
        app.open_selected_file_location();
        ui.close();
    }
    if ui.button(tr_menu("&Install location")).clicked() {
        app.open_selected_install_location();
        ui.close();
    }
    if ui.button(tr_menu("Open &Web Page")).clicked() {
        app.open_selected_about_page();
        ui.close();
    }
    if ui.button(tr_menu("&Open key in Regedit")).clicked() {
        app.open_selected_in_regedit();
        ui.close();
    }
    ui.separator();
    ui.menu_button(tr_menu("&Copy to Clipboard..."), |ui| {
        for (i, label) in [
            "&Full information",
            "Program name",
            "Full registry path",
            "Uninstall string",
            "Product code / GUID",
        ]
        .iter()
        .enumerate()
        {
            if ui.button(tr_menu(label)).clicked() {
                app.copy_choice(i);
                ui.close();
            }
        }
    });
    ui.separator();
    if ui.button(tr_menu("&Rename...")).clicked() {
        app.open_rename_prompt();
        ui.close();
    }
    if ui.button(tr("Edit custom note...")).clicked() {
        app.open_note_prompt();
        ui.close();
    }
    if ui.button(tr("Send to junk scanner")).clicked() {
        app.start_junk_scan(false);
        ui.close();
    }
    if ui.button(tr_menu("Show tree&map")).clicked() {
        app.tab = MainTab::Treemap;
        ui.close();
    }
    if ui.button(tr_menu("&Delete registry key")).clicked() {
        app.request_delete_registry_keys();
        ui.close();
    }
    if ui.button(tr("Delete application folder")).clicked() {
        app.request_delete_install_folders();
        ui.close();
    }
    ui.separator();
    ui.menu_button(tr_menu("&Search online"), |ui| {
        for (label, svc) in [
            ("Google", OnlineService::Google),
            ("FileHippo.com", OnlineService::FileHippo),
            ("SourceForge.net", OnlineService::SourceForge),
            ("FossHub.com", OnlineService::FossHub),
            ("AlternativeTo", OnlineService::AlternativeTo),
            ("GitHub.com", OnlineService::GitHub),
            ("Slant.co", OnlineService::SlantCo),
        ] {
            if ui.button(label).clicked() {
                app.open_online_search(svc);
                ui.close();
            }
        }
    });
    ui.menu_button(tr("Rate..."), |ui| {
        for (label, value) in [("Good", 10), ("Neutral", 0), ("Bad", -10)] {
            if ui.button(tr(label)).clicked() {
                app.apply_rating(value);
                ui.close();
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_app() -> BcuApp {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx, WindowTheme::Dark);
        let settings = crate::settings::Settings::default();
        let mut entry = app_model::entry::ApplicationUninstallerEntry::default();
        entry.instance_id = 42;
        BcuApp {
            ctx,
            settings,
            entries: vec![entry],
            visible: vec![0],
            rows: vec![RowItem::Entry(0)],
            selected: std::collections::HashSet::new(),
            checked: std::collections::HashSet::new(),
            selection_anchor: None,
            filtering: rcu_functions::application_list::FilteringState::default(),
            active_quick_filter: None,
            advanced_list: None,
            advanced_list_name: None,
            advanced_list_dirty: false,
            sort_column: Column::Name,
            sort_order: SortOrder::None,
            tab: MainTab::Apps,
            icons: std::collections::HashMap::new(),
            startup_entries: Vec::new(),
            startup: crate::app::StartupState::default(),
            junk: crate::app::JunkState::default(),
            uninstall: crate::app::UninstallState::default(),
            post_uninstall: None,
            dialogs: crate::app::Dialogs::default(),
            ratings: None,
            cert_cache: rcu_functions::application_list::CertificateCache::new("test-cache.xml"),
            scan_rx: None,
            update_rx: None,
            scanning: false,
            scan_progress: 0.0,
            scan_message: String::new(),
            update_available: None,
            update_checked: false,
            status_override: None,
            data_dir: std::path::PathBuf::from("."),
            last_export_dir: String::new(),
            focus_search: false,
            treemap_cache: None,
            data_generation: 0,
            startup_of_scan: 0,
            exiting: false,
        }
    }

    fn pass(ctx: &egui::Context, app: &mut BcuApp, events: Vec<egui::Event>) -> egui::Pos2 {
        let mut origin = egui::Pos2::ZERO;
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1200.0, 800.0),
            )),
            events,
            ..Default::default()
        };
        let cols = visible_columns(app);
        let total_width = total_width_for(app, &cols);
        let mut output = ctx.run_ui(raw, |ui| {
            origin = ui.next_widget_position();
            draw_entry_row(app, ui, 0, &cols, total_width);
        });
        output.textures_delta.clear();
        origin
    }

    #[test]
    fn visible_columns_respects_hidden_setting_and_keeps_name() {
        let mut app = test_app();
        assert_eq!(visible_columns(&app).len(), Column::ALL.len());
        app.settings
            .set_column_hidden(Column::Publisher.index() as i32, true);
        assert!(!visible_columns(&app).contains(&Column::Publisher));
        for c in Column::ALL {
            app.settings.set_column_hidden(c.index() as i32, true);
        }
        assert_eq!(visible_columns(&app), vec![Column::Name]);
    }

    #[test]
    fn finishing_uninstall_asks_for_leftover_scan_and_collects_targets() {
        let mut app = test_app();
        let done = app.entries[0].clone();
        let bulk = std::sync::Arc::new(engine::uninstaller::BulkUninstallEntry::new(
            done,
            true,
            engine::uninstaller::UninstallStatus::Completed,
        ));
        let task = engine::uninstaller::create_bulk_uninstall_task(
            vec![bulk],
            engine::uninstaller::BulkUninstallConfiguration::default(),
        );
        app.uninstall.show = true;
        app.uninstall.task = Some(task);
        app.uninstall.finished = true;
        app.settings.messages_remove_junk = crate::settings::YesNoAsk::Ask;
        app.close_uninstall_window();
        assert!(app.dialogs.junk_prompt.is_some());
        let flow = app.post_uninstall.expect("post-uninstall flow");
        assert_eq!(flow.targets.len(), 1);
        assert_eq!(flow.targets[0].instance_id, 42);
        assert_eq!(
            app.settings.messages_remove_junk,
            crate::settings::YesNoAsk::Ask
        );
    }

    #[test]
    fn clicking_row_label_selects_the_entry() {
        let mut app = test_app();
        let ctx = app.ctx.clone();
        let origin = pass(&ctx, &mut app, Vec::new());
        let click_pos = origin + egui::vec2(150.0, ROW_HEIGHT / 2.0);

        pass(&ctx, &mut app, vec![egui::Event::PointerMoved(click_pos)]);
        pass(
            &ctx,
            &mut app,
            vec![egui::Event::PointerButton {
                pos: click_pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        pass(
            &ctx,
            &mut app,
            vec![egui::Event::PointerButton {
                pos: click_pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );

        assert!(
            app.selected.contains(&42),
            "row click should select the entry; selected={:?}",
            app.selected
        );
    }
}
