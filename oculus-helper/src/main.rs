//! Port of `OculusHelper.Program` (`Program.cs`).

mod oculus_app;
mod oculus_manager;
mod paths;
mod service;

use helper_tools::console;
use helper_tools::result_win32::ResultWin32;
use helper_tools::{
    extract_href_code_from_exception, object_to_console_output, setup_encoding,
    write_exception_to_log,
};
use oculus_manager::ManagerError;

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
        return match oculus_manager::query_oculus_apps() {
            Ok(apps) => {
                for app in &apps {
                    if let Ok(text) = object_to_console_output(app) {
                        console::write_line(&text);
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
        return match oculus_manager::remove_app(&args[1]) {
            Ok(()) => ResultWin32::ERROR_SUCCESS.0,
            // The C# /uninstall block does not log the IOException case.
            Err(ManagerError::Io(exception)) => extract_href_code_from_exception(&exception).0,
            // C# returns ERROR_SUCCESS from the generic Exception catch.
            Err(ManagerError::Other(exception)) => {
                let _ = write_exception_to_log(&exception);
                ResultWin32::ERROR_SUCCESS.0
            }
        };
    }

    ResultWin32::ERROR_BAD_ARGUMENTS.0
}
