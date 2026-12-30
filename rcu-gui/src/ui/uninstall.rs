//! Bulk uninstall progress window, ported from `UninstallerWindow` and the
//! task/entry state exposed by `UninstallTools.Uninstaller`.

use eframe::egui;

use crate::app::BcuApp;
use crate::i18n::{tr, tr_args};
use crate::theme::{self, ButtonKind};
use engine::uninstaller::{BulkUninstallTask, UninstallStatus};

pub fn show(app: &mut BcuApp, ctx: &egui::Context) {
    if !app.uninstall.show {
        return;
    }
    let Some(task) = app.uninstall.task.clone() else {
        app.uninstall.show = false;
        return;
    };
    let mut open = true;
    let mut close_requested = false;

    egui::Window::new(tr("Uninstalling applications"))
        .open(&mut open)
        .default_size([760.0, 480.0])
        .collapsible(false)
        .show(ctx, |ui| {
            uninstall_body(app, ui, &task, &mut close_requested);
        });

    if !open && app.uninstall.finished {
        close_requested = true;
    }
    if close_requested {
        app.close_uninstall_window();
    }
}

fn uninstall_body(
    app: &mut BcuApp,
    ui: &mut egui::Ui,
    task: &std::sync::Arc<BulkUninstallTask>,
    close_requested: &mut bool,
) {
    let entries = task.all_uninstallers_list();
    let total = entries.len();
    let completed = entries
        .iter()
        .filter(|e| {
            matches!(
                e.current_status(),
                UninstallStatus::Completed
                    | UninstallStatus::Failed
                    | UninstallStatus::Skipped
                    | UninstallStatus::Invalid
                    | UninstallStatus::Protected
            )
        })
        .count();
    let running = entries.iter().filter(|e| e.is_running()).count();
    let failed = entries
        .iter()
        .filter(|e| e.current_status() == UninstallStatus::Failed)
        .count();

    let fraction = if total > 0 {
        completed as f32 / total as f32
    } else {
        0.0
    };
    let p = theme::current(ui);
    ui.add(
        egui::ProgressBar::new(fraction)
            .show_percentage()
            .animate(!task.finished())
            .fill(p.accent)
            .desired_width(ui.available_width()),
    );
    ui.horizontal(|ui| {
        let completed_s = completed.to_string();
        let total_s = total.to_string();
        ui.label(tr_args(
            "{completed} / {total} finished",
            &[("completed", &completed_s), ("total", &total_s)],
        ));
        if running > 0 {
            let running_s = running.to_string();
            ui.label(tr_args("{count} running", &[("count", &running_s)]));
        }
        if failed > 0 {
            let failed_s = failed.to_string();
            ui.colored_label(
                p.danger,
                tr_args("{count} failed", &[("count", &failed_s)]),
            );
        }
        if task.aborted() {
            ui.label(tr("Aborting..."));
        }
    });
    ui.separator();

    egui::ScrollArea::vertical()
        .id_salt("uninstall_entries")
        .auto_shrink([false, false])
        .max_height(300.0)
        .show(ui, |ui| {
            egui::Grid::new("uninstall_grid")
                .num_columns(4)
                .striped(true)
                .show(ui, |ui| {
                    ui.strong(tr("Application"));
                    ui.strong(tr("Silent"));
                    ui.strong(tr("Status"));
                    ui.strong("");
                    ui.end_row();
                    for entry in entries {
                        ui.label(entry.display_name_aspect());
                        ui.label(entry.is_silent_aspect());
                        let status = entry.status_aspect();
                        let color = match entry.current_status() {
                            UninstallStatus::Failed => Some(p.danger),
                            UninstallStatus::Completed => Some(p.success),
                            UninstallStatus::Uninstalling => Some(p.accent),
                            UninstallStatus::Protected | UninstallStatus::Invalid => {
                                Some(p.warning)
                            }
                            _ => None,
                        };
                        match color {
                            Some(c) => ui.colored_label(c, status),
                            None => ui.label(status),
                        };
                        ui.horizontal(|ui| match entry.current_status() {
                            UninstallStatus::Waiting => {
                                if ui.small_button(tr("Skip")).clicked() {
                                    entry.skip_waiting(false);
                                }
                                if ui.small_button(tr("Pause")).clicked() {
                                    entry.pause();
                                }
                            }
                            UninstallStatus::Paused => {
                                if ui.small_button(tr("Resume")).clicked() {
                                    entry.resume();
                                }
                            }
                            UninstallStatus::Uninstalling => {
                                if ui.small_button(tr("Skip")).clicked() {
                                    entry.skip_waiting(false);
                                }
                                if ui.small_button(tr("Force")).clicked() {
                                    entry.force_finished();
                                }
                            }
                            _ => {}
                        });
                        ui.end_row();
                    }
                });
        });

    ui.separator();
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if !task.finished() {
            if !task.aborted() {
                if theme::button(ui, ButtonKind::Secondary, true, tr("Abort")).clicked() {
                    task.set_aborted(true);
                }
            }
            if theme::button(ui, ButtonKind::Ghost, true, tr("Skip all waiting")).clicked() {
                for entry in entries {
                    entry.skip_waiting(false);
                }
            }
        } else {
            let _ = &app.uninstall.quiet;
            if theme::button(ui, ButtonKind::Primary, true, tr("Close")).clicked() {
                *close_requested = true;
            }
            if theme::button(ui, ButtonKind::Secondary, true, tr("Refresh application list"))
                .clicked()
            {
                app.start_scan();
            }
        }
    });
}
