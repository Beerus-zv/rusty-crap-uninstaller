//! Startup manager window, ported from `StartupManagerWindow`.

use app_model::startup::StartupKind;
use eframe::egui;

use crate::app::{BcuApp, StartupFilter};
use crate::i18n::{tr, tr_args};
use crate::theme::{self, ButtonKind};

pub fn show(app: &mut BcuApp, ctx: &egui::Context) {
    if !app.startup.show {
        return;
    }
    let mut open = true;
    let mut reload = false;
    let mut delete = false;
    let mut backup = false;

    egui::Window::new(tr(app_model::localisation::STARTUP_MANAGER_MESSAGE_DELETE_TITLE))
        .open(&mut open)
        .default_size([900.0, 580.0])
        .collapsible(false)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(tr("Show:"));
                egui::ComboBox::from_id_salt("startup_filter")
                    .selected_text(match app.startup.filter {
                        StartupFilter::All => tr("All"),
                        StartupFilter::Startup => tr("Startup entries"),
                        StartupFilter::Tasks => tr("Scheduled tasks"),
                        StartupFilter::BrowserHelpers => tr("Browser helpers"),
                        StartupFilter::Services => tr("Services"),
                    })
                    .show_ui(ui, |ui| {
                        for (label, f) in [
                            ("All", StartupFilter::All),
                            ("Startup entries", StartupFilter::Startup),
                            ("Scheduled tasks", StartupFilter::Tasks),
                            ("Browser helpers", StartupFilter::BrowserHelpers),
                            ("Services", StartupFilter::Services),
                        ] {
                            ui.selectable_value(&mut app.startup.filter, f, tr(label));
                        }
                    });
                if theme::button(ui, ButtonKind::Ghost, true, tr("Refresh")).clicked() {
                    reload = true;
                }
                if theme::button(ui, ButtonKind::Ghost, true, tr("Select all")).clicked() {
                    for i in app.filtered_startup_indices() {
                        app.startup.checked.insert(i);
                    }
                }
                if theme::button(ui, ButtonKind::Ghost, true, tr("Deselect all")).clicked() {
                    app.startup.checked.clear();
                }
                ui.separator();
                ui.label(tr("Backup folder:"));
                ui.add(
                    egui::TextEdit::singleline(&mut app.startup.backup_dir)
                        .desired_width(220.0)
                        .hint_text(tr("Folder for startup backups")),
                );
                if theme::button(
                    ui,
                    ButtonKind::Secondary,
                    !app.startup.checked.is_empty(),
                    tr("Backup selected"),
                )
                .clicked()
                {
                    backup = true;
                }
                if theme::button(
                    ui,
                    ButtonKind::Primary,
                    !app.startup.checked.is_empty(),
                    tr("Remove selected"),
                )
                .clicked()
                {
                    delete = true;
                }
            });

            if app.startup.loading {
                ui.add(egui::Spinner::new());
                ui.label(tr("Loading startup entries..."));
                return;
            }

            ui.separator();
            let indices = app.filtered_startup_indices();
            egui::ScrollArea::vertical()
                .id_salt("startup_list")
                .auto_shrink([false, false])
                .max_height((ui.available_height() - 130.0).max(160.0))
                .show(ui, |ui| {
                    egui::Grid::new("startup_grid")
                        .num_columns(5)
                        .striped(true)
                        .show(ui, |ui| {
                            ui.strong("");
                            ui.strong(tr("Name"));
                            ui.strong(tr("Publisher"));
                            ui.strong(tr("Command"));
                            ui.strong(tr("Kind"));
                            ui.end_row();
                            for i in indices {
                                let Some(entry) = app.startup.items.get(i) else {
                                    continue;
                                };
                                let mut checked = app.startup.checked.contains(&i);
                                if ui.checkbox(&mut checked, "").changed() {
                                    if checked {
                                        app.startup.checked.insert(i);
                                    } else {
                                        app.startup.checked.remove(&i);
                                    }
                                }
                                let name = entry
                                    .to_display_string()
                                    .or_else(|| entry.program_name.clone())
                                    .unwrap_or_default();
                                let selected = app.startup.selected == Some(i);
                                let resp = ui.selectable_label(selected, name);
                                if resp.clicked() {
                                    app.startup.selected = Some(i);
                                }
                                resp.context_menu(|ui| {
                                    if ui.button(tr("Remove")).clicked() {
                                        app.startup.checked.clear();
                                        app.startup.checked.insert(i);
                                        delete = true;
                                        ui.close();
                                    }
                                    if ui.button(tr("Open file location")).clicked() {
                                        if let Some(path) = &entry.command_file_path {
                                            let _ = crate::shell::open_folder(
                                                &std::path::Path::new(path)
                                                    .parent()
                                                    .unwrap_or(std::path::Path::new(path))
                                                    .to_string_lossy(),
                                            );
                                        }
                                        ui.close();
                                    }
                                    if ui.button(tr("Copy long string")).clicked() {
                                        let _ = crate::clipboard::set_text(
                                            &entry.to_long_string(),
                                        );
                                        ui.close();
                                    }
                                });
                                ui.label(entry.company.clone().unwrap_or_default());
                                ui.add(
                                    egui::Label::new(entry.command.clone().unwrap_or_default())
                                        .truncate(),
                                );
                                ui.label(tr(kind_label(&entry.kind)));
                                ui.end_row();
                            }
                        });
                });

            ui.separator();
            ui.heading(tr("Details"));
            if let Some(entry) = app.startup.selected.and_then(|i| app.startup.items.get(i)) {
                egui::Grid::new("startup_details")
                    .num_columns(2)
                    .striped(true)
                    .show(ui, |ui| {
                        ui.strong(tr("Name"));
                        ui.label(entry.program_name.clone().unwrap_or_default());
                        ui.end_row();
                        ui.strong(tr("Command"));
                        ui.label(entry.command.clone().unwrap_or_default());
                        ui.end_row();
                        ui.strong(tr("File"));
                        ui.label(entry.command_file_path.clone().unwrap_or_default());
                        ui.end_row();
                        ui.strong(tr("Publisher"));
                        ui.label(entry.company.clone().unwrap_or_default());
                        ui.end_row();
                        ui.strong(tr("Location"));
                        ui.label(
                            entry.full_long_name().or_else(|| entry.parent_long_name.clone()).unwrap_or_default(),
                        );
                        ui.end_row();
                        ui.strong(tr("All users"));
                        ui.label(if entry.all_users { tr("Yes") } else { tr("No") });
                        ui.end_row();
                        ui.strong(tr("Disabled"));
                        ui.label(if entry.disabled { tr("Yes") } else { tr("No") });
                        ui.end_row();
                        ui.strong(tr("Backup"));
                        ui.label(entry.backup_path.clone().unwrap_or_default());
                        ui.end_row();
                    });
                ui.horizontal(|ui| {
                    if theme::button(ui, ButtonKind::Secondary, true, tr("Open location")).clicked()
                    {
                        engine::startup::open_startup_entry_locations(
                            std::slice::from_ref(entry),
                        );
                    }
                    if let Some(path) = &entry.command_file_path {
                        if theme::button(ui, ButtonKind::Ghost, true, tr("Open file location"))
                            .clicked()
                        {
                            let parent = std::path::Path::new(path)
                                .parent()
                                .unwrap_or(std::path::Path::new(path));
                            let _ = crate::shell::open_folder(&parent.to_string_lossy());
                        }
                    }
                    if theme::button(ui, ButtonKind::Ghost, true, tr("Copy details")).clicked() {
                        let _ = crate::clipboard::set_text(&entry.to_long_string());
                    }
                });
            } else {
                ui.label(tr("Select an entry to see its details."));
            }
        });

    if !open {
        app.startup.show = false;
    }
    if reload {
        app.open_startup_manager(true);
    }
    if backup {
        let dir = if app.startup.backup_dir.is_empty() {
            app.default_data_dir_string()
        } else {
            app.startup.backup_dir.clone()
        };
        let _ = std::fs::create_dir_all(&dir);
        let mut indices: Vec<usize> = app.startup.checked.iter().copied().collect();
        indices.sort_unstable();
        for i in indices {
            if let Some(entry) = app.startup.items.get_mut(i) {
                engine::startup::create_backup(entry, &dir);
            }
        }
        app.status_override = Some(tr_args("Backed up startup entries to {dir}", &[("dir", &dir)]));
    }
    if delete {
        app.request_delete_startups();
    }
}

fn kind_label(kind: &StartupKind) -> &'static str {
    match kind {
        StartupKind::Normal => "Startup",
        StartupKind::Browser { .. } => "Browser helper",
        StartupKind::Service => "Service",
        StartupKind::Task { .. } => "Task",
    }
}
