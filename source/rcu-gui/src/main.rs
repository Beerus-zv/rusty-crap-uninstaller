#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod clipboard;
mod external_tools;
mod i18n;
mod settings;
mod shell;
mod theme;
mod ui;

fn main() -> eframe::Result {
    let Some(_guard) = shell::acquire_single_instance() else {
        return Ok(());
    };
    let icon = egui::IconData {
        rgba: include_bytes!("../assets/rcu-app-256.rgba").to_vec(),
        width: 256,
        height: 256,
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Rusty Crap Uninstaller")
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([800.0, 520.0])
            .with_icon(std::sync::Arc::new(icon)),
        ..Default::default()
    };
    eframe::run_native(
        "Rusty Crap Uninstaller",
        options,
        Box::new(|cc| Ok(Box::new(app::BcuApp::new(cc)))),
    )
}
