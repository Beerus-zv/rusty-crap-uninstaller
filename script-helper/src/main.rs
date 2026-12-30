//! Port of `ScriptHelper.Program` (`Program.cs`).

mod registry;
mod tweaks;

use std::io;

use helper_tools::console;
use helper_tools::result_win32::ResultWin32;
use helper_tools::{
    ConsoleValue, key_value_list_to_console_output, setup_encoding, to_exception,
    write_message_to_log,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum QueryType {
    None,
    Uninstall,
    List,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ParsedArgs {
    query_type: QueryType,
    app_id: Option<String>,
}

#[derive(Debug)]
enum ScriptError {
    Format(String),
    Argument(String),
    Io(io::Error),
    Other(String),
}

fn process_commandline_arguments<I: IntoIterator<Item = String>>(
    args: I,
) -> Result<ParsedArgs, String> {
    let mut query_type = QueryType::None;
    let mut app_id: Option<String> = None;

    for arg in args {
        match arg.to_lowercase().as_str() {
            "u" | "uninstall" => {
                if query_type != QueryType::None {
                    return Err("Multiple commands specified".to_string());
                }
                query_type = QueryType::Uninstall;
            }
            "l" | "list" => {
                if query_type != QueryType::None {
                    return Err("Multiple commands specified".to_string());
                }
                query_type = QueryType::List;
            }
            _ => {
                if app_id.is_some() {
                    return Err("Too many parameters".to_string());
                }
                app_id = Some(arg);
            }
        }
    }

    if query_type == QueryType::None {
        return Err("No commands specified".to_string());
    }
    if query_type == QueryType::Uninstall && app_id.is_none() {
        return Err("Missing ID parameter for what to uninstall".to_string());
    }

    Ok(ParsedArgs { query_type, app_id })
}

fn log_format_exception(message: &str) {
    let _ = write_message_to_log(&format!("System.FormatException: {message}"));
}

fn log_argument_exception(message: &str) {
    let _ = write_message_to_log(&format!("System.ArgumentException: {message}"));
}

fn log_io_exception(error: &io::Error) {
    match error.raw_os_error() {
        Some(code) => {
            let exception = to_exception(ResultWin32(code), None, true);
            let _ = helper_tools::write_exception_to_log(&exception);
        }
        None => {
            let _ = write_message_to_log(&format!("System.Exception: {error}"));
        }
    }
}

fn log_other_exception(message: &str) {
    let _ = write_message_to_log(&format!("System.Exception: {message}"));
}

fn execute(parsed: ParsedArgs) -> Result<(), ScriptError> {
    match parsed.query_type {
        QueryType::Uninstall => {
            let app_id = parsed.app_id.unwrap_or_default();
            console::write_line(&format!("Uninstalling {app_id}"));
            let entry = tweaks::get_entry(&app_id).ok_or_else(|| {
                ScriptError::Argument(
                    "Could not find a tweak with this name to uninstall".to_string(),
                )
            })?;
            (entry.on_uninstall)().map_err(ScriptError::Io)?;
        }
        QueryType::List => {
            let entries = tweaks::get_console_output().map_err(ScriptError::Other)?;
            for result in entries {
                let converted: Vec<(String, ConsoleValue)> = result
                    .into_iter()
                    .map(|(key, value)| (key, ConsoleValue::String(value)))
                    .collect();
                let output = key_value_list_to_console_output(&converted)
                    .map_err(|error| ScriptError::Other(error.to_string()))?;
                console::write_line(&output);
            }
        }
        QueryType::None => {
            // Unreachable after argument parsing, kept for parity with the C# switch.
            console::write_line("Accepted commands:\nlist\nuninstall <id>");
        }
    }
    Ok(())
}

fn run(args: Vec<String>) -> Result<(), ScriptError> {
    let parsed = process_commandline_arguments(args).map_err(ScriptError::Format)?;
    execute(parsed)
}

fn main() {
    setup_encoding();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = match run(args) {
        Ok(()) => ResultWin32::ERROR_SUCCESS.0,
        Err(ScriptError::Format(message)) => {
            log_format_exception(&message);
            ResultWin32::ERROR_BAD_ARGUMENTS.0
        }
        Err(ScriptError::Argument(message)) => {
            log_argument_exception(&message);
            ResultWin32::ERROR_UNEXP_NET_ERR.0
        }
        Err(ScriptError::Io(error)) => {
            log_io_exception(&error);
            ResultWin32::ERROR_UNEXP_NET_ERR.0
        }
        Err(ScriptError::Other(message)) => {
            log_other_exception(&message);
            ResultWin32::ERROR_UNEXP_NET_ERR.0
        }
    };
    std::process::exit(code);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<ParsedArgs, String> {
        process_commandline_arguments(args.iter().map(|arg| arg.to_string()))
    }

    #[test]
    fn accepts_list_and_uninstall_aliases_case_insensitively() {
        assert_eq!(
            parse(&["LIST"]),
            Ok(ParsedArgs {
                query_type: QueryType::List,
                app_id: None
            })
        );
        assert_eq!(
            parse(&["U", "Tweak-MouseAcceleration"]),
            Ok(ParsedArgs {
                query_type: QueryType::Uninstall,
                app_id: Some("Tweak-MouseAcceleration".to_string())
            })
        );
        assert_eq!(
            parse(&["Tweak-MouseAcceleration", "uninstall"]),
            Ok(ParsedArgs {
                query_type: QueryType::Uninstall,
                app_id: Some("Tweak-MouseAcceleration".to_string())
            })
        );
    }

    #[test]
    fn rejects_malformed_arguments_in_csharp_order() {
        assert_eq!(parse(&[]), Err("No commands specified".to_string()));
        assert_eq!(
            parse(&["uninstall"]),
            Err("Missing ID parameter for what to uninstall".to_string())
        );
        assert_eq!(
            parse(&["list", "uninstall"]),
            Err("Multiple commands specified".to_string())
        );
        assert_eq!(
            parse(&["list", "a", "b"]),
            Err("Too many parameters".to_string())
        );
        // An extra ID alongside list is accepted but ignored by the switch.
        assert_eq!(
            parse(&["list", "extra"]),
            Ok(ParsedArgs {
                query_type: QueryType::List,
                app_id: Some("extra".to_string())
            })
        );
    }
}
