//! Port of `WinUpdateHelper.Program` (`Program.cs`).
//!
//! Commands:
//! - `u[ninstall] UpdateID` — uninstall an update
//! - `l[ist]`               — list updates

mod hresult;
mod update_manager;

use helper_tools::console;
use helper_tools::result_win32::ResultWin32;
use helper_tools::{setup_encoding, write_message_to_log};
use hresult::convert_hresult_to_details;
use update_manager::UpdateError;

/// Exit code reported by the CLR for an unhandled managed exception.
/// C#: `ConvertHresultToDetails` throws `ArgumentException` inside the
/// `COMException` catch block, so the exception escapes `Main`.
const CLR_UNHANDLED_EXCEPTION: i32 = 0xE043_4352u32 as i32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum QueryType {
    None,
    Uninstall,
    List,
}

struct ParsedArgs {
    query_type: QueryType,
    update_id: Option<String>,
}

/// Port of `ProcessCommandlineArguments`. Error strings are the
/// `ArgumentException` messages thrown by the C# original.
fn process_commandline_arguments<I>(args: I) -> Result<ParsedArgs, String>
where
    I: IntoIterator<Item = String>,
{
    let mut parsed = ParsedArgs {
        query_type: QueryType::None,
        update_id: None,
    };

    for arg in args {
        match arg.to_lowercase().as_str() {
            "u" | "uninstall" => {
                if parsed.query_type != QueryType::None {
                    return Err("Multiple commands specified".into());
                }
                parsed.query_type = QueryType::Uninstall;
            }
            "l" | "list" => {
                if parsed.query_type != QueryType::None {
                    return Err("Multiple commands specified".into());
                }
                parsed.query_type = QueryType::List;
            }
            _ => {
                if parsed.query_type != QueryType::Uninstall {
                    return Err(format!("Unknown argument: {arg}"));
                }
                if parsed.update_id.is_some() {
                    return Err("Multiple UpdateIDs specified".into());
                }
                parsed.update_id = Some(arg);
            }
        }
    }

    if parsed.query_type == QueryType::None {
        return Err("No commands specified".into());
    }
    if parsed.query_type == QueryType::Uninstall && parsed.update_id.is_none() {
        return Err("No UpdateID specified".into());
    }

    Ok(parsed)
}

fn log_argument_exception(message: &str) {
    let _ = write_message_to_log(&format!("System.ArgumentException: {message}"));
}

fn report_generic_exception(type_name: &str, message: &str) -> i32 {
    let _ = write_message_to_log(&format!("{type_name}: {message}"));
    console::write_line(&format!("Error: {message}"));
    ResultWin32::ERROR_UNEXP_NET_ERR.0
}

fn run(args: &[String]) -> i32 {
    // C#: `Console.OutputEncoding = Encoding.Unicode;` guarded by catch(IOException).
    setup_encoding();

    let parsed = match process_commandline_arguments(args.iter().cloned()) {
        Ok(parsed) => parsed,
        Err(message) => {
            log_argument_exception(&message);
            console::write_line(&format!("Error: {message}"));
            return ResultWin32::ERROR_UNEXP_NET_ERR.0;
        }
    };

    let outcome = match parsed.query_type {
        QueryType::Uninstall => {
            let update_id = parsed.update_id.as_deref().unwrap_or_default();
            update_manager::uninstall_update(update_id)
        }
        QueryType::List => update_manager::write_update_list(),
        QueryType::None => unreachable!("validated during argument parsing"),
    };

    match outcome {
        Ok(()) => ResultWin32::ERROR_SUCCESS.0,
        Err(UpdateError::Canceled) => ResultWin32::ERROR_CANCELLED.0,
        Err(UpdateError::Com { hresult, message }) => {
            let _ = write_message_to_log(&format!(
                "System.Runtime.InteropServices.COMException (0x{:08X}): {message}",
                hresult as u32
            ));
            match convert_hresult_to_details(hresult) {
                Ok(details) => {
                    console::write_line(&format!("Error: {details}"));
                    ResultWin32::ERROR_UNEXP_NET_ERR.0
                }
                // C#: the ArgumentException thrown by ConvertHresultToDetails is
                // raised inside the catch handler and is not caught again.
                Err(unknown) => {
                    eprintln!(
                        "Unhandled exception. System.ArgumentException: {}",
                        unknown.message()
                    );
                    CLR_UNHANDLED_EXCEPTION
                }
            }
        }
        Err(UpdateError::Argument(message)) => {
            report_generic_exception("System.ArgumentException", &message)
        }
        Err(UpdateError::Timeout(message)) => {
            report_generic_exception("System.TimeoutException", &message)
        }
    }
}

fn main() {
    // .NET renders unhandled ArgumentException messages the same way; the
    // unknown-HRESULT path exits without writing to the console.
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = run(&args);
    std::process::exit(code);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<ParsedArgs, String> {
        process_commandline_arguments(args.iter().map(|s| s.to_string()))
    }

    #[test]
    fn list_accepts_short_and_long_forms() {
        for arg in ["l", "L", "list", "LiSt"] {
            let parsed = parse(&[arg]).unwrap();
            assert_eq!(parsed.query_type, QueryType::List);
            assert!(parsed.update_id.is_none());
        }
    }

    #[test]
    fn uninstall_requires_update_id() {
        assert_eq!(parse(&["u"]).err().unwrap(), "No UpdateID specified");
        let parsed = parse(&["u", "abc-123"]).unwrap();
        assert_eq!(parsed.query_type, QueryType::Uninstall);
        assert_eq!(parsed.update_id.as_deref(), Some("abc-123"));
    }

    #[test]
    fn update_id_before_command_is_rejected() {
        assert_eq!(
            parse(&["abc", "u"]).err().unwrap(),
            "Unknown argument: abc"
        );
    }

    #[test]
    fn list_rejects_trailing_arguments() {
        assert_eq!(
            parse(&["list", "extra"]).err().unwrap(),
            "Unknown argument: extra"
        );
    }

    #[test]
    fn duplicate_update_id_is_rejected() {
        assert_eq!(
            parse(&["u", "one", "two"]).err().unwrap(),
            "Multiple UpdateIDs specified"
        );
    }

    #[test]
    fn duplicate_commands_are_rejected() {
        assert_eq!(
            parse(&["u", "u"]).err().unwrap(),
            "Multiple commands specified"
        );
        assert_eq!(
            parse(&["list", "u"]).err().unwrap(),
            "Multiple commands specified"
        );
    }

    #[test]
    fn no_arguments_is_rejected() {
        assert_eq!(parse(&[]).err().unwrap(), "No commands specified");
    }
}
