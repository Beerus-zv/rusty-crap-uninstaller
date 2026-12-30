//! Junk scanner window, ported from `JunkRemoveWindow` / `JunkRemover`.

use eframe::egui;

use crate::app::{BcuApp, PathPurpose};
use crate::i18n::{tr, tr_args};
use crate::theme::{self, ButtonKind};

pub fn show(app: &mut BcuApp, ctx: &egui::Context) {
    if !app.junk.show {
        return;
    }
    let mut open = true;
    let mut rescan = false;
    let mut backup = false;
    let mut delete = false;

    let window_title = if app.junk.program_files_mode {
        tr("Program files leftovers")
    } else {
        tr("Leftover removal")
    };
    egui::Window::new(window_title)
    .open(&mut open)
    .default_size([820.0, 560.0])
    .collapsible(false)
    .show(ctx, |ui| {
        let p = theme::current(ui);
        if app.junk.loading {
            ui.add(
                egui::ProgressBar::new(app.junk.progress)
                    .show_percentage()
                    .animate(true)
                    .fill(p.accent)
                    .desired_width(ui.available_width()),
            );
            ui.label(&app.junk.status);
            return;
        }

        ui.horizontal(|ui| {
            let count = app.junk.results.len().to_string();
            ui.label(tr_args("{count} items found", &[("count", &count)]));
            if theme::button(ui, ButtonKind::Ghost, true, tr("Select all")).clicked() {
                for i in 0..app.junk.results.len() {
                    app.junk.checked.insert(i);
                }
            }
            if theme::button(ui, ButtonKind::Ghost, true, tr("Deselect all")).clicked() {
                app.junk.checked.clear();
            }
            if theme::button(ui, ButtonKind::Ghost, true, tr("Select good and better")).clicked() {
                for (i, r) in app.junk.results.iter().enumerate() {
                    let level = r.confidence().get_confidence();
                    if matches!(
                        level,
                        app_model::junk::confidence::ConfidenceLevel::Good
                            | app_model::junk::confidence::ConfidenceLevel::VeryGood
                    ) {
                        app.junk.checked.insert(i);
                    }
                }
            }
            if theme::button(ui, ButtonKind::Ghost, true, tr("Rescan")).clicked() {
                rescan = true;
            }
        });

        if app.settings.advanced_simulate {
            ui.colored_label(
                p.warning,
                tr("Simulation mode is enabled - nothing will be removed."),
            );
        }

        ui.separator();
        let half = (ui.available_height() - 140.0).max(160.0);
        egui::ScrollArea::vertical()
            .id_salt("junk_list")
            .auto_shrink([false, false])
            .max_height(half)
            .show(ui, |ui| {
                egui::Grid::new("junk_grid")
                    .num_columns(4)
                    .striped(true)
                    .show(ui, |ui| {
                        ui.strong("");
                        ui.strong(tr("Name"));
                        ui.strong(tr("Confidence"));
                        ui.strong(tr("Source"));
                        ui.end_row();
                        for (i, r) in app.junk.results.iter().enumerate() {
                            let mut checked = app.junk.checked.contains(&i);
                            if ui.checkbox(&mut checked, "").changed() {
                                if checked {
                                    app.junk.checked.insert(i);
                                } else {
                                    app.junk.checked.remove(&i);
                                }
                            }
                            let is_selected = app.junk.selected == Some(i);
                            if ui.selectable_label(is_selected, r.get_display_name()).clicked() {
                                app.junk.selected = Some(i);
                            }
                            let conf = r.confidence().get_confidence();
                            let color = match conf {
                                app_model::junk::confidence::ConfidenceLevel::VeryGood => {
                                    Some(p.success)
                                }
                                app_model::junk::confidence::ConfidenceLevel::Good => {
                                    Some(theme::Palette::tint(p.panel, p.success, 0.75))
                                }
                                app_model::junk::confidence::ConfidenceLevel::Questionable => {
                                    Some(p.warning)
                                }
                                app_model::junk::confidence::ConfidenceLevel::Bad => {
                                    Some(p.danger)
                                }
                                app_model::junk::confidence::ConfidenceLevel::Unknown => None,
                            };
                            let label = conf.localised_name();
                            let resp = match color {
                                Some(c) => ui.colored_label(c, label),
                                None => ui.label(label),
                            };
                            let parts = r.confidence().confidence_parts();
                            if !parts.is_empty() {
                                let detail: Vec<String> = parts
                                    .iter()
                                    .map(|p| format!("{}: {}", p.change, p.reason_str()))
                                    .collect();
                                resp.on_hover_text(detail.join("\n"));
                            }
                            ui.label(r.source().category_name());
                            ui.end_row();
                        }
                    });
            });

        ui.separator();
        ui.heading(tr("Details"));
        let detail = app
            .junk
            .selected
            .and_then(|i| app.junk.results.get(i))
            .map(|r| (r.to_long_string(), r.get_display_name()));
        match detail {
            Some((long, _)) => {
                egui::ScrollArea::vertical()
                    .id_salt("junk_details")
                    .max_height(80.0)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.label(long);
                    });
            }
            None => {
                ui.label(tr("Select an item to see its details."));
            }
        }

        ui.separator();
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if theme::button(
                ui,
                ButtonKind::Primary,
                !app.junk.checked.is_empty(),
                tr("Delete selected"),
            )
            .clicked()
            {
                delete = true;
            }
            if theme::button(
                ui,
                ButtonKind::Secondary,
                app.junk.results.len() > 0,
                tr("Delete all"),
            )
            .clicked()
            {
                app.confirm(
                    tr("Remove all junk"),
                    tr("Remove every item found by the junk scanner?"),
                    tr("Remove all"),
                    crate::app::ConfirmAction::DeleteJunk {
                        all: true,
                        backup: false,
                    },
                );
            }
            if theme::button(
                ui,
                ButtonKind::Secondary,
                !app.junk.checked.is_empty(),
                tr("Backup..."),
            )
            .clicked()
            {
                backup = true;
            }
            if theme::button(ui, ButtonKind::Ghost, app.junk.selected.is_some(), tr("Open"))
                .clicked()
            {
                if let Some(i) = app.junk.selected {
                    if let Some(r) = app.junk.results.get(i) {
                        if let Err(e) = r.open() {
                            app.message(tr("Leftover removal"), e);
                        }
                    }
                }
            }
        });
    });

    if !open {
        if app.junk.loading && app.junk.rx.is_some() {
            app.junk.show = true;
        } else {
            app.junk.show = false;
            if app.junk.post_uninstall {
                app.finish_post_uninstall();
            }
        }
    }
    if rescan {
        let program_files = app.junk.program_files_mode;
        app.start_junk_scan(program_files);
    }
    if backup {
        let initial = if app.startup.backup_dir.is_empty() {
            app.default_data_dir_string()
        } else {
            app.startup.backup_dir.clone()
        };
        let title = tr("Backup junk");
        let hint = tr("Folder to store the backed up junk in");
        app.open_path_prompt(PathPurpose::JunkBackupFolder, &title, &hint, &initial);
    }
    if delete {
        app.ask_confirm_junk(false);
    }
}
