//! Port of HelperTools shared by all executables (console output, logging, Win32 results)

pub mod console;
pub mod extensions;
pub mod helper_tools;
pub mod log_writer;
pub mod result_win32;

pub use extensions::{
    ExceptionInfo, ExceptionKind, get_system_message, is_error, is_success, to_exception,
};
pub use helper_tools::{
    ConsoleProperties, ConsoleValue, HelperToolsError, extract_href_code,
    extract_href_code_from_exception, key_value_list_to_console_output, object_to_console_output,
    setup_encoding,
};
pub use log_writer::{
    LogWriter, log_filename_for_binary, start_logging, stop_logging, write_exception_to_log,
    write_message_to_log,
};
pub use result_win32::{ResultCom, ResultWin32};
