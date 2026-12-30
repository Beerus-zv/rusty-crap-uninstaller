//! Dialogs and tool windows ported from the WinForms forms: settings,
//! properties, about, legend, first-start, news, clipboard copy, ratings,
//! rename/note prompts, path prompts, confirmations and message boxes.

use eframe::egui;

use crate::app::{BcuApp, ConfirmAction, PropertiesDialog, TextPromptKind};
use crate::i18n::{tr, tr_args, LANGUAGES};
use crate::settings::{DoubleClickAction, SortOrder, WindowTheme, YesNoAsk};
use crate::theme::{self, ButtonKind};

pub fn show_all(app: &mut BcuApp, ctx: &egui::Context) {
    settings_dialog(app, ctx);
    properties_dialog(app, ctx);
    about_dialog(app, ctx);
    legend_dialog(app, ctx);
    first_start_dialog(app, ctx);
    news_dialog(app, ctx);
    clipboard_dialog(app, ctx);
    rating_dialog(app, ctx);
    rename_dialog(app, ctx);
    note_dialog(app, ctx);
    path_prompt_dialog(app, ctx);
    junk_prompt_dialog(app, ctx);
    confirm_dialog(app, ctx);
    message_dialog(app, ctx);
}

/// `MessageBoxes.LookForJunkQuestion` with the `Remember choice` checkbox.
fn junk_prompt_dialog(app: &mut BcuApp, ctx: &egui::Context) {
    let Some(mut prompt) = app.dialogs.junk_prompt.clone() else {
        return;
    };
    let mut answer: Option<bool> = None;
    let mut closed = false;
    let resp = egui::Modal::new(egui::Id::unique("junk_prompt_modal")).show(ctx, |ui| {
        ui.heading(tr("Junk/Leftover removal"));
        ui.label(tr("Do you want to look for leftovers from performed uninstallation(s)?"));
        ui.label(tr("Please note that this feature is intended only for power users that understand how it works. It is not necessary to remove these files and they will not affect system performance in any meaningful way."));
        ui.separator();
        ui.checkbox(&mut prompt.remember, tr("Remember choice"));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if theme::button(ui, ButtonKind::Secondary, true, tr("No")).clicked() {
                answer = Some(false);
            }
            if theme::button(ui, ButtonKind::Primary, true, tr("Yes")).clicked() {
                answer = Some(true);
            }
        });
    });
    if resp.should_close() && answer.is_none() {
        closed = true;
    }
    if let Some(yes) = answer {
        app.dialogs.junk_prompt = None;
        app.answer_junk_prompt(yes, prompt.remember);
    } else if closed {
        app.dialogs.junk_prompt = None;
        app.answer_junk_prompt(false, false);
    } else {
        app.dialogs.junk_prompt = Some(prompt);
    }
}

fn settings_dialog(app: &mut BcuApp, ctx: &egui::Context) {
    if !app.dialogs.settings {
        return;
    }
    let mut open = true;
    let mut apply = false;
    let mut cancel = false;
    let mut preview_theme: Option<WindowTheme> = None;
    egui::Window::new(tr("Settings"))
        .open(&mut open)
        .default_size([720.0, 560.0])
        .collapsible(false)
        .show(ctx, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("settings_scroll")
                .auto_shrink([false, false])
                .max_height((ctx.content_rect().height() - 220.0).clamp(240.0, 760.0))
                .show(ui, |ui| {
                    let s = &mut app.settings;

                    egui::CollapsingHeader::new(tr("List and filters"))
                        .id_salt("set_list")
                        .default_open(true)
                        .show(ui, |ui| {
                            ui.checkbox(&mut s.uninstaller_list_use_checkboxes, tr("Select using checkboxes"));
                            ui.checkbox(&mut s.uninstaller_list_use_groups, tr("Show items in groups"));
                            ui.checkbox(&mut s.uninstaller_list_show_legend, tr("Show color legend"));
                            ui.checkbox(&mut s.filter_hide_microsoft, tr("Hide published by Microsoft"));
                            ui.checkbox(&mut s.filter_show_system_components, tr("Show system components"));
                            ui.checkbox(&mut s.filter_show_store_apps, tr("Show Windows Store apps"));
                            ui.checkbox(&mut s.filter_show_win_features, tr("Show Windows features"));
                            ui.checkbox(&mut s.filter_show_updates, tr("Show updates"));
                            ui.checkbox(&mut s.filter_show_protected, tr("Show protected items"));
                            ui.checkbox(&mut s.filter_show_tweaks, tr("Show tweaks"));
                            ui.checkbox(&mut s.advanced_test_certificates, tr("Highlight certified uninstallers"));
                            ui.checkbox(&mut s.advanced_test_invalid, tr("Highlight missing uninstallers"));
                            ui.checkbox(&mut s.advanced_display_orphans, tr("Show unregistered applications"));
                            ui.checkbox(&mut s.advanced_highlight_special, tr("Highlight special uninstallers"));
                            ui.checkbox(&mut s.misc_colorblind, tr("Color-blind mode"));
                            ui.horizontal(|ui| {
                                ui.label(tr("Sort order"));
                                egui::ComboBox::from_id_salt("set_sort_order")
                                    .selected_text(s.uninstaller_list_sort_order.as_csharp())
                                    .show_ui(ui, |ui| {
                                        for v in [SortOrder::None, SortOrder::Ascending, SortOrder::Descending] {
                                            ui.selectable_value(
                                                &mut s.uninstaller_list_sort_order,
                                                v,
                                                v.as_csharp(),
                                            );
                                        }
                                    });
                                ui.label(tr("Sort column"));
                                ui.add(egui::DragValue::new(&mut s.uninstaller_list_sort_column).range(0..=20));
                            });
                            ui.horizontal(|ui| {
                                ui.label(tr("Double clicking in application list"));
                                egui::ComboBox::from_id_salt("set_dbl_click")
                                    .selected_text(s.uninstaller_list_double_click_action.as_csharp())
                                    .show_ui(ui, |ui| {
                                        for v in [
                                            DoubleClickAction::OpenProperties,
                                            DoubleClickAction::Uninstall,
                                            DoubleClickAction::DoNothing,
                                        ] {
                                            ui.selectable_value(
                                                &mut s.uninstaller_list_double_click_action,
                                                v,
                                                v.as_csharp(),
                                            );
                                        }
                                    });
                            });
                            ui.checkbox(
                                &mut s.misc_auto_load_default_list,
                                tr("Automatically load Uninstall List named \"Default.bcul\" on start"),
                            );
                            ui.checkbox(&mut s.cache_certificates, tr("Cache certificates"));
                            ui.checkbox(&mut s.cache_app_info, tr("Cache application info"));
                            ui.checkbox(&mut s.show_tree_map, tr("Show treemap"));
                        });

                    egui::CollapsingHeader::new(tr("Uninstallation"))
                        .id_salt("set_uninstall")
                        .show(ui, |ui| {
                            ui.checkbox(&mut s.uninstall_concurrency, tr("Concurrent uninstalling"));
                            ui.horizontal(|ui| {
                                ui.label(tr("Max concurrent"));
                                ui.add(egui::DragValue::new(&mut s.uninstall_concurrent_max_count).range(1..=32));
                            });
                            ui.checkbox(&mut s.uninstall_concurrent_one_loud, tr("Limit loud uninstallers to one"));
                            ui.checkbox(
                                &mut s.uninstall_concurrent_disable_manual_collision_protection,
                                tr("Disable manual uninstaller collision protection"),
                            );
                            ui.checkbox(&mut s.quiet_retry_failed_once, tr("Retry failed quiet uninstallers once"));
                            ui.checkbox(&mut s.quiet_auto_kill_stuck, tr("Auto-kill stuck quiet uninstallers"));
                            ui.checkbox(&mut s.quiet_automatization, tr("Quiet automatization"));
                            ui.checkbox(&mut s.quiet_automatization_kill_stuck, tr("Automatization kill stuck"));
                            ui.checkbox(&mut s.quiet_use_daemon, tr("Use helper daemon"));
                            ui.checkbox(&mut s.advanced_disable_protection, tr("Disable protection"));
                            ui.checkbox(&mut s.advanced_simulate, tr("Simulate uninstalls"));
                            ui.checkbox(&mut s.uninstall_prevent_shutdown, tr("Prevent shutdown during uninstall"));
                            ui.horizontal(|ui| {
                                ui.label(tr("Create restore point before uninstalling"));
                                yes_no_ask_combo(ui, "set_restore_points", &mut s.messages_restore_points);
                            });
                        });

                    egui::CollapsingHeader::new(tr("Detection"))
                        .id_salt("set_scan")
                        .show(ui, |ui| {
                            ui.checkbox(&mut s.scan_registry, tr("Registry (recommended to leave enabled)"));
                            ui.checkbox(&mut s.scan_pre_defined, tr("Based on pre-defined rules"));
                            ui.checkbox(&mut s.scan_steam, tr("Steam"));
                            ui.checkbox(&mut s.scan_store_apps, tr("Windows Store Apps"));
                            ui.checkbox(&mut s.scan_win_updates, tr("Windows Update"));
                            ui.checkbox(&mut s.scan_win_features, tr("Windows Features"));
                            ui.checkbox(&mut s.scan_chocolatey, tr("Chocolatey"));
                            ui.checkbox(&mut s.scan_scoop, tr("Scoop"));
                            ui.checkbox(&mut s.scan_oculus, tr("Oculus Store"));
                            ui.checkbox(&mut s.scan_drives, tr("Drives (detects unregistered apps)"));
                            ui.checkbox(
                                &mut s.folders_auto_detect,
                                tr("Try to detect custom installation folders automatically"),
                            );
                            ui.checkbox(&mut s.folders_scan_removable, tr("Scan removable drives"));
                            ui.horizontal(|ui| {
                                ui.label(tr("Custom program folders"));
                                ui.text_edit_singleline(&mut s.folders_custom_program_dirs);
                            });
                        });

                    egui::CollapsingHeader::new(tr("Interface"))
                        .id_salt("set_general")
                        .show(ui, |ui| {
                            ui.checkbox(&mut s.toolbars_show_toolbar, tr("Show toolbar"));
                            ui.checkbox(&mut s.toolbars_show_statusbar, tr("Show status bar"));
                            ui.checkbox(&mut s.toolbars_show_settings, tr("Show settings button"));
                            ui.horizontal(|ui| {
                                ui.label(tr("Theme"));
                                let before = s.window_theme;
                                egui::ComboBox::from_id_salt("set_window_theme")
                                    .selected_text(match s.window_theme {
                                        WindowTheme::Dark => tr("Dark"),
                                        WindowTheme::Light => tr("Light"),
                                        WindowTheme::System => tr("System"),
                                    })
                                    .show_ui(ui, |ui| {
                                        for (label, value) in [
                                            ("Dark", WindowTheme::Dark),
                                            ("Light", WindowTheme::Light),
                                            ("System", WindowTheme::System),
                                        ] {
                                            ui.selectable_value(&mut s.window_theme, value, tr(label));
                                        }
                                    });
                                if s.window_theme != before {
                                    preview_theme = Some(s.window_theme);
                                }
                            });
                            ui.checkbox(&mut s.window_dpi_aware, tr("Enable DPI-aware interface scaling"));
                            ui.checkbox(&mut s.misc_check_for_updates, tr("Search for updates on startup"));
                            ui.checkbox(&mut s.misc_send_statistics, tr("Send anonymous usage statistics"));
                            ui.checkbox(&mut s.misc_user_ratings, tr("Enable user ratings of applications"));
                            ui.checkbox(&mut s.debug, tr("Debug mode"));
                            ui.horizontal(|ui| {
                                ui.label(tr("Application language:"));
                                language_combo(ui, "set_language", &mut s.language);
                            });
                            ui.horizontal(|ui| {
                                ui.label(tr("User id"));
                                ui.add(egui::DragValue::new(&mut s.misc_user_id).range(0..=u64::MAX));
                            });
                        });

                    egui::CollapsingHeader::new(tr("External tools"))
                        .id_salt("set_messages")
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(tr("Remove junk"));
                                yes_no_ask_combo(ui, "set_remove_junk", &mut s.messages_remove_junk);
                            });
                            ui.horizontal(|ui| {
                                ui.label(tr("Backup before leftover removal"));
                                yes_no_ask_combo(ui, "set_backup_leftovers", &mut s.backup_leftovers);
                            });
                            ui.checkbox(
                                &mut s.messages_ask_remove_loud_items,
                                tr("Ask to remove loud uninstallers from a quiet task"),
                            );
                            ui.checkbox(&mut s.messages_show_all_bad_junk, tr("Always show junk with low confidence"));
                            ui.checkbox(&mut s.misc_feedback_nag_never_show, tr("Never ask for feedback or help"));
                            ui.checkbox(&mut s.misc_feedback_nag_shown, tr("Feedback prompt already shown"));
                            ui.checkbox(&mut s.external_enable, tr("Enable execution of external applications"));
                            ui.label(tr("Pre-uninstall commands"));
                            ui.add(
                                egui::TextEdit::multiline(&mut s.external_pre_commands)
                                    .desired_rows(2)
                                    .desired_width(f32::INFINITY)
                                    .hint_text(tr("One command per line")),
                            );
                            ui.label(tr("Post-uninstall commands"));
                            ui.add(
                                egui::TextEdit::multiline(&mut s.external_post_commands)
                                    .desired_rows(2)
                                    .desired_width(f32::INFINITY)
                                    .hint_text(tr("One command per line")),
                            );
                        });
                });
            ui.separator();
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if theme::button(ui, ButtonKind::Secondary, true, tr("Cancel")).clicked() {
                    cancel = true;
                }
                if theme::button(ui, ButtonKind::Primary, true, tr("Apply")).clicked() {
                    apply = true;
                }
            });
        });
    if let Some(t) = preview_theme {
        app.apply_theme_preview(t);
    }
    if open && !apply && !cancel {
        return;
    }
    if apply {
        app.apply_settings();
    } else {
        app.cancel_settings();
    }
}

fn language_combo(ui: &mut egui::Ui, id: &str, value: &mut String) {
    let current = if value.is_empty() {
        tr("Default")
    } else {
        match LANGUAGES.iter().find(|l| l.code == value.as_str()) {
            Some(def) => def.display.to_string(),
            None => tr("Default"),
        }
    };
    egui::ComboBox::from_id_salt(id)
        .selected_text(current)
        .width(220.0)
        .show_ui(ui, |ui| {
            if ui.selectable_label(value.is_empty(), tr("Default")).clicked() {
                value.clear();
            }
            ui.separator();
            for def in LANGUAGES {
                if ui
                    .selectable_label(value == def.code, def.display)
                    .clicked()
                {
                    *value = def.code.to_string();
                }
            }
        });
}

fn yes_no_ask_combo(ui: &mut egui::Ui, id: &str, value: &mut YesNoAsk) {
    egui::ComboBox::from_id_salt(id)
        .selected_text(value.as_csharp())
        .show_ui(ui, |ui| {
            for v in [YesNoAsk::Ask, YesNoAsk::Yes, YesNoAsk::No] {
                ui.selectable_value(value, v, v.as_csharp());
            }
        });
}

fn properties_dialog(app: &mut BcuApp, ctx: &egui::Context) {
    let Some(mut dialog) = app.dialogs.properties.clone() else {
        return;
    };
    let entry = app.entry_by_id(dialog.id).cloned();
    let mut open = true;
    let title = tr_args("Properties - {name}", &[("name", &dialog.entry_name)]);
    egui::Window::new(title)
        .open(&mut open)
        .default_size([620.0, 480.0])
        .collapsible(false)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                for (label, tab) in [
                    ("Overview", rcu_functions::properties::InfoType::Overview),
                    ("File info", rcu_functions::properties::InfoType::FileInfo),
                    ("Certificate", rcu_functions::properties::InfoType::Certificate),
                    ("Registry", rcu_functions::properties::InfoType::Registry),
                ] {
                    if ui.selectable_label(dialog.tab == tab, tr(label)).clicked() {
                        dialog.tab = tab;
                        dialog.loaded_tab = None;
                    }
                }
            });
            ui.separator();
            if dialog.loaded_tab != Some(dialog.tab) {
                if let Some(entry) = &entry {
                    dialog.rows = rcu_functions::properties::get_info(entry, dialog.tab);
                    dialog.loaded_tab = Some(dialog.tab);
                }
            }
            egui::ScrollArea::vertical()
                .id_salt("props_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    egui::Grid::new("props_grid")
                        .num_columns(2)
                        .striped(true)
                        .show(ui, |ui| {
                            for (key, value) in &dialog.rows {
                                ui.strong(key);
                                ui.add(
                                    egui::Label::new(value)
                                        .wrap_mode(egui::TextWrapMode::Wrap),
                                );
                                ui.end_row();
                            }
                        });
                });
        });
    if open {
        app.dialogs.properties = Some(dialog);
    } else {
        app.dialogs.properties = None;
    }
}

fn about_dialog(app: &mut BcuApp, ctx: &egui::Context) {
    if !app.dialogs.about {
        return;
    }
    let mut open = true;
    egui::Window::new(tr("About Rusty Crap Uninstaller"))
        .open(&mut open)
        .resizable(false)
        .collapsible(false)
        .show(ctx, |ui| {
            ui.heading("Rusty Crap Uninstaller");
            ui.label("Editor: Andrés_z");
            ui.label(format!("{} {}", tr("Version"), env!("CARGO_PKG_VERSION")));
            ui.label(tr("Bulk program uninstaller, ported to Rust with egui."));
            ui.label(tr("Copyright (c) Marcin Szeniak and contributors."));
            ui.label(tr("Licensed under the Apache License 2.0."));
            ui.separator();
            ui.label("Original project: https://github.com/Klocman/Bulk-Crap-Uninstaller");
        });
    app.dialogs.about = open;
}

fn legend_dialog(app: &mut BcuApp, ctx: &egui::Context) {
    if !app.dialogs.legend {
        return;
    }
    let mut open = true;
    let colors = app.colors();
    egui::Window::new(tr("Legend"))
        .open(&mut open)
        .resizable(false)
        .collapsible(false)
        .show(ctx, |ui| {
            for (label, argb) in [
                ("Verified certificate", colors.verified_color),
                ("Unverified certificate", colors.unverified_color),
                ("Missing uninstaller", colors.invalid_color),
                ("Unregistered application", colors.unregistered_color),
                ("Windows feature", colors.windows_feature_color),
                ("Store application", colors.windows_store_app_color),
            ] {
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::hover());
                    ui.painter().rect_filled(
                        rect,
                        egui::CornerRadius::same(3),
                        crate::app::argb_to_color(argb),
                    );
                    ui.label(tr(label));
                });
            }
        });
    app.dialogs.legend = open;
}

fn first_start_dialog(app: &mut BcuApp, ctx: &egui::Context) {
    if !app.dialogs.first_start {
        return;
    }
    let resp = egui::Modal::new(egui::Id::unique("first_start_modal")).show(ctx, |ui| {
        ui.heading(tr("Welcome to Rusty Crap Uninstaller"));
        ui.label(tr("This looks like the first time you are running Rusty Crap Uninstaller."));
        ui.label(tr("Scanning starts automatically. Press F5 to refresh the list at any time."));
        ui.separator();
        ui.checkbox(&mut app.settings.misc_send_statistics, tr("Send anonymous usage statistics"));
        ui.checkbox(&mut app.settings.misc_check_for_updates, tr("Search for updates on startup"));
        ui.checkbox(&mut app.settings.misc_user_ratings, tr("Enable user ratings of applications"));
        ui.separator();
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if theme::button(ui, ButtonKind::Secondary, true, tr("Open settings")).clicked() {
                app.settings.misc_first_run = false;
                app.dialogs.first_start = false;
                let _ = app.settings.save();
                app.open_settings();
            }
            if theme::button(ui, ButtonKind::Primary, true, tr("Continue")).clicked() {
                app.settings.misc_first_run = false;
                app.dialogs.first_start = false;
                let _ = app.settings.save();
            }
        });
    });
    if resp.should_close() {
        app.settings.misc_first_run = false;
        app.dialogs.first_start = false;
        let _ = app.settings.save();
    }
}

fn news_dialog(app: &mut BcuApp, ctx: &egui::Context) {
    if !app.dialogs.news {
        return;
    }
    let mut open = true;
    egui::Window::new(tr("News and feedback"))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .show(ctx, |ui| {
            ui.label(format!("{} https://bcuninstaller.com", tr("Project website:")));
            ui.label(format!(
                "{} https://github.com/Klocman/Bulk-Crap-Uninstaller/issues",
                tr("Issue tracker:")
            ));
            ui.horizontal(|ui| {
                if ui.button(tr("Open project website")).clicked() {
                    let _ = crate::shell::open_url("https://bcuninstaller.com");
                }
                if ui.button(tr("Open issue tracker")).clicked() {
                    let _ = crate::shell::open_url(
                        "https://github.com/Klocman/Bulk-Crap-Uninstaller/issues",
                    );
                }
            });
        });
    app.dialogs.news = open;
}

fn clipboard_dialog(app: &mut BcuApp, ctx: &egui::Context) {
    if !app.dialogs.clipboard {
        return;
    }
    let choices = [
        (0, tr("Full information")),
        (1, tr("Names")),
        (2, tr("Registry keys")),
        (3, tr("Uninstall strings")),
        (4, tr("Product codes")),
    ];
    let mut copy = None;
    let mut close = false;
    let resp = egui::Modal::new(egui::Id::unique("clipboard_modal")).show(ctx, |ui| {
        ui.heading(tr("Copy to clipboard"));
        for (value, label) in &choices {
            if ui
                .radio(app.dialogs.clipboard_choice == *value, label)
                .clicked()
            {
                app.dialogs.clipboard_choice = *value;
            }
        }
        ui.separator();
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if theme::button(ui, ButtonKind::Secondary, true, tr("Cancel")).clicked() {
                close = true;
            }
            if theme::button(ui, ButtonKind::Primary, true, tr("Copy")).clicked() {
                copy = Some(app.dialogs.clipboard_choice);
                close = true;
            }
        });
    });
    if close || resp.should_close() {
        app.dialogs.clipboard = false;
    }
    if let Some(choice) = copy {
        app.copy_choice(choice);
    }
}

fn rating_dialog(app: &mut BcuApp, ctx: &egui::Context) {
    if !app.dialogs.rating {
        return;
    }
    let mut apply = false;
    let mut close = false;
    let resp = egui::Modal::new(egui::Id::unique("rating_modal")).show(ctx, |ui| {
        ui.heading(tr("Rate selected applications"));
        for (value, label) in [(10, tr("Good")), (0, tr("Neutral")), (-10, tr("Bad"))] {
            if ui
                .radio(app.dialogs.rating_choice == value, &label)
                .clicked()
            {
                app.dialogs.rating_choice = value;
            }
        }
        ui.separator();
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if theme::button(ui, ButtonKind::Secondary, true, tr("Cancel")).clicked() {
                close = true;
            }
            if theme::button(ui, ButtonKind::Primary, true, tr("Apply")).clicked() {
                apply = true;
                close = true;
            }
        });
    });
    if close || resp.should_close() {
        app.dialogs.rating = false;
    }
    if apply {
        let choice = app.dialogs.rating_choice;
        app.apply_rating(choice);
    }
}

fn rename_dialog(app: &mut BcuApp, ctx: &egui::Context) {
    let Some(mut prompt) = app.dialogs.rename.clone() else {
        return;
    };
    let mut submit = false;
    let mut cancel = false;
    let resp = egui::Modal::new(egui::Id::unique("rename_modal")).show(ctx, |ui| {
        ui.heading(&prompt.title);
        let edit = ui.add(
            egui::TextEdit::singleline(&mut prompt.text)
                .desired_width(320.0)
                .hint_text(tr("New display name")),
        );
        if edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            submit = true;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if theme::button(ui, ButtonKind::Secondary, true, tr("Cancel")).clicked() {
                cancel = true;
            }
            if theme::button(ui, ButtonKind::Primary, true, tr("Rename")).clicked() {
                submit = true;
            }
        });
    });
    if submit {
        app.apply_text_prompt(prompt.kind, prompt.id, &prompt.text);
        app.dialogs.rename = None;
    } else if cancel || resp.should_close() {
        app.dialogs.rename = None;
    } else {
        app.dialogs.rename = Some(prompt);
    }
}

fn note_dialog(app: &mut BcuApp, ctx: &egui::Context) {
    let Some(mut prompt) = app.dialogs.note.clone() else {
        return;
    };
    let mut submit = false;
    let mut cancel = false;
    let resp = egui::Modal::new(egui::Id::unique("note_modal")).show(ctx, |ui| {
        ui.heading(&prompt.title);
        let edit = ui.add(
            egui::TextEdit::singleline(&mut prompt.text)
                .desired_width(320.0)
                .hint_text(tr("Custom note")),
        );
        if edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            submit = true;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if theme::button(ui, ButtonKind::Secondary, true, tr("Cancel")).clicked() {
                cancel = true;
            }
            if theme::button(ui, ButtonKind::Primary, true, tr("Save")).clicked() {
                submit = true;
            }
        });
    });
    if submit {
        app.apply_text_prompt(prompt.kind, prompt.id, &prompt.text);
        app.dialogs.note = None;
    } else if cancel || resp.should_close() {
        app.dialogs.note = None;
    } else {
        app.dialogs.note = Some(prompt);
    }
}

fn path_prompt_dialog(app: &mut BcuApp, ctx: &egui::Context) {
    let Some(mut prompt) = app.dialogs.path_prompt.clone() else {
        return;
    };
    let mut submit = false;
    let mut cancel = false;
    let resp = egui::Modal::new(egui::Id::unique("path_prompt_modal")).show(ctx, |ui| {
        ui.heading(&prompt.title);
        ui.label(&prompt.hint);
        let edit = ui.add(
            egui::TextEdit::singleline(&mut prompt.text)
                .desired_width(480.0)
                .hint_text(tr("Path")),
        );
        if edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            submit = true;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if theme::button(ui, ButtonKind::Secondary, true, tr("Cancel")).clicked() {
                cancel = true;
            }
            if theme::button(ui, ButtonKind::Ghost, true, tr("Paste")).clicked() {
                if let Some(text) = crate::clipboard::get_text() {
                    prompt.text = text;
                }
            }
            if theme::button(ui, ButtonKind::Primary, true, tr("OK")).clicked() {
                submit = true;
            }
        });
    });
    if submit {
        let purpose = prompt.purpose;
        let text = prompt.text.clone();
        app.dialogs.path_prompt = None;
        app.handle_path_prompt(purpose, &text);
    } else if cancel || resp.should_close() {
        app.dialogs.path_prompt = None;
    } else {
        app.dialogs.path_prompt = Some(prompt);
    }
}

fn confirm_dialog(app: &mut BcuApp, ctx: &egui::Context) {
    let Some(confirm) = app.dialogs.confirm.clone() else {
        return;
    };
    let mut accepted = false;
    let mut cancelled = false;
    let resp = egui::Modal::new(egui::Id::unique("confirm_modal")).show(ctx, |ui| {
        ui.heading(&confirm.title);
        ui.label(&confirm.text);
        ui.separator();
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if theme::button(ui, ButtonKind::Secondary, true, tr("Cancel")).clicked() {
                cancelled = true;
            }
            if theme::button(ui, ButtonKind::Primary, true, &confirm.yes_text).clicked() {
                accepted = true;
            }
        });
    });
    if accepted {
        let action = confirm.action.clone();
        app.dialogs.confirm = None;
        apply_confirm(app, action);
    } else if cancelled || resp.should_close() {
        app.dialogs.confirm = None;
    }
}

fn apply_confirm(app: &mut BcuApp, action: ConfirmAction) {
    match action {
        ConfirmAction::Uninstall {
            ids,
            quiet,
            safe_mode,
        } => app.begin_uninstall(ids, quiet, safe_mode),
        ConfirmAction::DeleteJunk { all, backup } => app.run_junk_action(all, backup),
        ConfirmAction::DeleteStartups { indices } => app.delete_startups(indices),
        ConfirmAction::ClearRatings => {
            if let Some(w) = app.ratings.as_mut() {
                w.manager.clear_ratings();
                let _ = w.manager.serialize_cache(&app.data_dir);
            }
            app.rebuild_visible();
            app.status_override = Some(tr("Ratings cleared"));
        }
        ConfirmAction::DeleteRegistryKeys { ids } => app.delete_registry_keys(ids),
        ConfirmAction::DeleteFolders { ids } => app.delete_selected_install_folders(ids),
    }
}

fn message_dialog(app: &mut BcuApp, ctx: &egui::Context) {
    let Some(message) = app.dialogs.message.clone() else {
        return;
    };
    let mut close = false;
    let resp = egui::Modal::new(egui::Id::unique("message_modal")).show(ctx, |ui| {
        ui.heading(&message.title);
        ui.label(&message.text);
        ui.separator();
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if theme::button(ui, ButtonKind::Primary, true, tr("OK")).clicked() {
                close = true;
            }
        });
    });
    if close || resp.should_close() {
        app.dialogs.message = None;
    }
}

/// Not used outside this module; keeps the unused import surface explicit.
#[allow(dead_code)]
fn _keep_properties(_: &PropertiesDialog, _: &TextPromptKind) {}
