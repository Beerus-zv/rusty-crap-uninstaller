//! Port of `StoreAppHelper.Program` (`Program.cs`).

mod app;
mod app_manager;
mod manifest;
mod paths;

use app_manager::ManagerError;
use helper_tools::console;
use helper_tools::result_win32::ResultWin32;
use helper_tools::{
    extract_href_code_from_exception, object_to_console_output, setup_encoding,
    write_exception_to_log,
};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = run(&args);
    std::process::exit(code);
}

fn is_switch(arg: &str, expected: &str) -> bool {
    arg.eq_ignore_ascii_case(expected)
}

fn run(args: &[String]) -> i32 {
    if args.is_empty() {
        return ResultWin32::ERROR_BAD_ARGUMENTS.0;
    }

    setup_encoding();

    if args.len() == 1 && is_switch(&args[0], "/query") {
        return match app_manager::query_apps() {
            Ok(apps) => {
                for app in &apps {
                    match object_to_console_output(app) {
                        Ok(text) => console::write_line(&text),
                        Err(error) => {
                            // Not reachable for App (six fixed properties), but mirror
                            // the C# unhandled path rather than dropping the row.
                            let _ = error;
                        }
                    }
                }
                ResultWin32::ERROR_SUCCESS.0
            }
            Err(ManagerError::Io(exception)) => {
                let _ = write_exception_to_log(&exception);
                extract_href_code_from_exception(&exception).0
            }
            Err(ManagerError::Other(exception)) => {
                let _ = write_exception_to_log(&exception);
                ResultWin32::ERROR_FUNCTION_FAILED.0
            }
        };
    }

    if args.len() == 2 && is_switch(&args[0], "/uninstall") {
        return match app_manager::uninstall_app(&args[1]) {
            Ok(()) => ResultWin32::ERROR_SUCCESS.0,
            Err(ManagerError::Io(exception)) => {
                // The C# /uninstall block does not log the IOException case.
                extract_href_code_from_exception(&exception).0
            }
            Err(ManagerError::Other(exception)) => {
                let _ = write_exception_to_log(&exception);
                ResultWin32::ERROR_FUNCTION_FAILED.0
            }
        };
    }

    ResultWin32::ERROR_BAD_ARGUMENTS.0
}
