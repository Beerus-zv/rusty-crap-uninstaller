//! Port of `UninstallerAutomatizer/Program.cs`.
//!
//! Usage: `RcuUninstallerAutomatizer.exe UninstallerType [/K] UninstallCommand`
//!        `RcuUninstallerAutomatizer.exe /d` (daemon mode)

mod automation;
mod localization;
mod main_window;
mod process;

use std::cell::RefCell;
use std::rc::Rc;

use helper_tools::log_writer::{log_filename_for_binary, stop_logging, LogWriter};

use crate::automation::handler::UninstallHandler;
use crate::main_window::AutomatizerWindow;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();

    // using (LogWriter.StartLogging()) { Application.Run(new MainWindow()); return ReturnValue; }
    let log_path = std::env::current_exe()
        .map(log_filename_for_binary)
        .unwrap_or_else(|_| std::path::PathBuf::from("RcuUninstallerAutomatizer.log"));
    let logger = LogWriter::start_logging(&log_path).ok();

    let handler = Rc::new(RefCell::new(UninstallHandler::new()));
    let return_value = handler.borrow().return_value_counter();

    let title = localization::current_strings().form_text;
    let window_handler = Rc::clone(&handler);
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([331.0, 301.0])
            .with_title(title),
        ..Default::default()
    };

    let run_result = eframe::run_native(
        title,
        options,
        Box::new(move |cc| {
            Ok(Box::new(AutomatizerWindow::new(
                cc,
                window_handler,
                args,
            )))
        }),
    );

    if let Err(e) = run_result {
        let _ = helper_tools::log_writer::write_message_to_log(&e.to_string());
    }

    // C# foreground automation/daemon threads keep the process alive after
    // Application.Run returns; wait for it before reporting the exit code.
    handler.borrow().join();
    let code = return_value.load(std::sync::atomic::Ordering::SeqCst);

    if let Some(logger) = logger {
        logger.dispose();
    }
    stop_logging();

    std::process::exit(code);
}
