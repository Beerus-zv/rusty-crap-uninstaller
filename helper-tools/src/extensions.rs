//! Port of `Microsoft.Win32.Interop.ResultWin32Extensions`
//! (`ResultWin32Extensions.cs`).

use std::fmt;

use windows::core::PWSTR;
use windows::Win32::System::Diagnostics::Debug::{
    FORMAT_MESSAGE_FROM_SYSTEM, FORMAT_MESSAGE_IGNORE_INSERTS, FormatMessageW,
};

use crate::result_win32::{ResultCom, ResultWin32};

const COR_E_INVALIDOPERATION: i32 = 0x8013_1509u32 as i32;
const COR_E_INVALIDDATA: i32 = 0x8013_1501u32 as i32;
const COR_E_UNAUTHORIZEDACCESS: i32 = 0x8007_0005u32 as i32;
const COR_E_FILENOTFOUND: i32 = 0x8007_0002u32 as i32;
const COR_E_INSUFFICIENTMEMORY: i32 = 0x8013_153Du32 as i32;
const COR_E_ARGUMENT: i32 = 0x8007_0057u32 as i32;
const COR_E_OPERATIONCANCELED: i32 = 0x8013_153Bu32 as i32;
const COR_E_NOTIMPLEMENTED: i32 = 0x8000_4001u32 as i32;
const COR_E_TIMEOUT: i32 = 0x8013_1505u32 as i32;

/// The .NET exception types selected by `ToException`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ExceptionKind {
    InvalidOperation,
    InvalidData,
    UnauthorizedAccess,
    FileNotFound,
    InsufficientMemory,
    Argument,
    OperationCanceled,
    NotImplemented,
    Timeout,
    Io,
}

impl ExceptionKind {
    /// Full .NET type name as it appears in `Exception.ToString()`.
    pub const fn type_name(self) -> &'static str {
        match self {
            ExceptionKind::InvalidOperation => "System.InvalidOperationException",
            ExceptionKind::InvalidData => "System.IO.InvalidDataException",
            ExceptionKind::UnauthorizedAccess => "System.UnauthorizedAccessException",
            ExceptionKind::FileNotFound => "System.IO.FileNotFoundException",
            ExceptionKind::InsufficientMemory => "System.InsufficientMemoryException",
            ExceptionKind::Argument => "System.ArgumentException",
            ExceptionKind::OperationCanceled => "System.OperationCanceledException",
            ExceptionKind::NotImplemented => "System.NotImplementedException",
            ExceptionKind::Timeout => "System.TimeoutException",
            ExceptionKind::Io => "System.IO.IOException",
        }
    }

    const fn default_hresult(self) -> i32 {
        match self {
            ExceptionKind::InvalidOperation => COR_E_INVALIDOPERATION,
            ExceptionKind::InvalidData => COR_E_INVALIDDATA,
            ExceptionKind::UnauthorizedAccess => COR_E_UNAUTHORIZEDACCESS,
            ExceptionKind::FileNotFound => COR_E_FILENOTFOUND,
            ExceptionKind::InsufficientMemory => COR_E_INSUFFICIENTMEMORY,
            ExceptionKind::Argument => COR_E_ARGUMENT,
            ExceptionKind::OperationCanceled => COR_E_OPERATIONCANCELED,
            ExceptionKind::NotImplemented => COR_E_NOTIMPLEMENTED,
            ExceptionKind::Timeout => COR_E_TIMEOUT,
            ExceptionKind::Io => 0x8013_1620u32 as i32,
        }
    }
}

/// Value representation of the .NET exception produced by `ToException`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExceptionInfo {
    pub kind: ExceptionKind,
    /// `None` matches the parameterless `UnauthorizedAccessException()`
    /// constructor used by the access-denied cases; other kinds carry the
    /// constructed message.
    pub message: Option<String>,
    pub hresult: i32,
}

impl ExceptionInfo {
    /// Formats the exception like `Exception.ToString()` without a stack trace:
    /// `System.IO.FileNotFoundException: <message>`, or just the type name
    /// when the exception was constructed without a message.
    pub fn to_dotnet_string(&self) -> String {
        match &self.message {
            Some(message) if !message.is_empty() => {
                format!("{}: {message}", self.kind.type_name())
            }
            _ => self.kind.type_name().to_owned(),
        }
    }
}

impl fmt::Display for ExceptionInfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_dotnet_string())
    }
}

impl std::error::Error for ExceptionInfo {}

/// Retrieves the system error message associated with the code via
/// `FormatMessageW`. Returns `None` when no message is available. The message
/// is trimmed, matching `buf.ToString().Trim()`.
pub fn get_system_message(error_code: ResultWin32) -> Option<String> {
    let mut buffer = [0u16; 1024];
    // SAFETY: buffer is a writable array of 1024 u16 elements and nSize matches its length.
    let format_count = unsafe {
        FormatMessageW(
            FORMAT_MESSAGE_FROM_SYSTEM | FORMAT_MESSAGE_IGNORE_INSERTS,
            None,
            error_code.0 as u32,
            0,
            PWSTR(buffer.as_mut_ptr()),
            buffer.len() as u32,
            None,
        )
    };

    if format_count == 0 {
        return None;
    }

    let length = (format_count as usize).min(buffer.len());
    let message = String::from_utf16_lossy(&buffer[..length]);
    Some(message.trim().to_owned())
}

/// Converts a Win32 error code to the matching .NET exception representation.
///
/// `additional_message` corresponds to the optional C# parameter of the same
/// name; `include_system_message` controls whether `FormatMessageW` output is
/// appended. Access-denied cases intentionally drop the computed message to
/// mirror `new UnauthorizedAccessException()`.
pub fn to_exception(
    error_code: ResultWin32,
    additional_message: Option<&str>,
    include_system_message: bool,
) -> ExceptionInfo {
    let mut message = error_code.name();

    if include_system_message
        && let Some(system_message) = get_system_message(error_code)
        && !system_message.trim().is_empty()
    {
        message.push_str(" | ");
        message.push_str(&system_message);
    }

    if let Some(additional) = additional_message
        && !additional.trim().is_empty()
    {
        message.push_str(" | ");
        message.push_str(additional);
    }

    let kind = match error_code {
        ResultWin32::ERROR_BAD_ENVIRONMENT | ResultWin32::ERROR_INVALID_FUNCTION => {
            ExceptionKind::InvalidOperation
        }
        ResultWin32::ERROR_INVALID_DATA => ExceptionKind::InvalidData,
        ResultWin32::ERROR_ACCESS_DENIED | ResultWin32::ERROR_NETWORK_ACCESS_DENIED => {
            ExceptionKind::UnauthorizedAccess
        }
        ResultWin32::ERROR_FILE_NOT_FOUND | ResultWin32::ERROR_PATH_NOT_FOUND => {
            ExceptionKind::FileNotFound
        }
        ResultWin32::ERROR_NOT_ENOUGH_MEMORY | ResultWin32::ERROR_NOT_ENOUGH_SERVER_MEMORY => {
            ExceptionKind::InsufficientMemory
        }
        ResultWin32::ERROR_INVALID_PARAMETER
        | ResultWin32::ERROR_DIRECTORY
        | ResultWin32::ERROR_UNKNOWN_PROPERTY
        | ResultWin32::ERROR_UNKNOWN_PRODUCT
        | ResultWin32::ERROR_UNKNOWN_FEATURE
        | ResultWin32::ERROR_UNKNOWN_COMPONENT => ExceptionKind::Argument,
        ResultWin32::ERROR_INSTALL_USEREXIT => ExceptionKind::OperationCanceled,
        ResultWin32::ERROR_CALL_NOT_IMPLEMENTED => ExceptionKind::NotImplemented,
        ResultWin32::WAIT_TIMEOUT | ResultWin32::ERROR_SEM_TIMEOUT => ExceptionKind::Timeout,
        _ => ExceptionKind::Io,
    };

    if kind == ExceptionKind::UnauthorizedAccess {
        return ExceptionInfo {
            kind,
            message: None,
            hresult: kind.default_hresult(),
        };
    }

    // IOException(message, hresult) stores the passed Win32 code as its HResult.
    let hresult = if kind == ExceptionKind::Io {
        error_code.0
    } else {
        kind.default_hresult()
    };

    ExceptionInfo {
        kind,
        message: Some(message),
        hresult,
    }
}

impl ResultWin32 {
    /// Converts this code to the matching .NET exception representation.
    pub fn to_exception(
        self,
        additional_message: Option<&str>,
        include_system_message: bool,
    ) -> ExceptionInfo {
        to_exception(self, additional_message, include_system_message)
    }

    /// System message for this code (`FormatMessageW`), if any.
    pub fn get_system_message(self) -> Option<String> {
        get_system_message(self)
    }
}

impl ResultCom {
    /// True when the value represents an error (`(int)comCode < 0`).
    pub fn is_error(self) -> bool {
        self.0 < 0
    }

    /// True when the value represents success (`(int)comCode >= 0`).
    pub fn is_success(self) -> bool {
        self.0 >= 0
    }
}

/// Free-function form of `ResultCom.IsError`.
pub fn is_error(com_code: ResultCom) -> bool {
    com_code.is_error()
}

/// Free-function form of `ResultCom.IsSuccess`.
pub fn is_success(com_code: ResultCom) -> bool {
    com_code.is_success()
}
