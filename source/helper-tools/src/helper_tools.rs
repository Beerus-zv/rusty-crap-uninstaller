//! Port of `Klocman.HelperTools` (`HelperTools.cs`).

use std::fmt;
use std::sync::OnceLock;

use regex::Regex;
use windows::Win32::System::Console::SetConsoleOutputCP;

use crate::extensions::ExceptionInfo;
use crate::result_win32::ResultWin32;

const UNICODE_CODEPAGE: u32 = 1200;

/// Closest portable equivalent of `Console.OutputEncoding = Encoding.Unicode`.
///
/// .NET switches its managed console writer to UTF-16LE. Rust's standard
/// console writer is UTF-8, so the observable platform step is switching the
/// Win32 console output code page to UTF-16LE (1200). Failures are ignored,
/// matching the C# catch of `IOException` on old .NET versions.
pub fn setup_encoding() {
    // SAFETY: SetConsoleOutputCP takes only a plain code page value and has no pointer preconditions.
    let _ = unsafe { SetConsoleOutputCP(UNICODE_CODEPAGE) };
}

fn href_regex() -> Option<&'static Regex> {
    static HREF_REGEX: OnceLock<Option<Regex>> = OnceLock::new();
    HREF_REGEX
        .get_or_init(|| Regex::new(r"0x[\d\w]{8}").ok())
        .as_ref()
}

/// Try to extract the error code from an error message. The message is expected
/// to contain a code in the format `0xXXXXXXXX`; if the code is not found or is
/// invalid, `ResultWin32::INVALID_ERROR_CODE` is returned.
pub fn extract_href_code(error_message: &str) -> ResultWin32 {
    let Some(regex) = href_regex() else {
        // INFALLIBLE: the pattern is a compile-time constant; only reachable if regex fails to build.
        return ResultWin32::INVALID_ERROR_CODE;
    };

    let Some(found) = regex.find(error_message) else {
        return ResultWin32::INVALID_ERROR_CODE;
    };

    let error_code = found.as_str();
    // C# checks string.Length (UTF-16 code units) < 8. Every match is "0x" plus
    // eight chars, so the check can never trip, but keep it to mirror the source.
    if error_code.encode_utf16().count() < 8 {
        return ResultWin32::INVALID_ERROR_CODE;
    }

    // C# takes errorCode[2..] (the two prefix characters are always ASCII) and
    // passes it to int.TryParse(HexNumber, InvariantCulture). A failed parse
    // leaves errorNumber at 0, which is ERROR_SUCCESS. HexNumber parses the
    // 32-bit two's-complement bit pattern, so "FFFFFFFF" becomes -1.
    let hex = &error_code[2..];
    let error_number = u32::from_str_radix(hex, 16)
        .map(|value| value as i32)
        .unwrap_or(0);

    let code = ResultWin32(error_number);
    if code.is_defined() {
        code
    } else {
        ResultWin32::INVALID_ERROR_CODE
    }
}

/// Exception overload of `ExtractHrefCode`. Uses the exception message first;
/// when no code can be extracted from it, the raw HResult is returned as-is.
pub fn extract_href_code_from_exception(error: &ExceptionInfo) -> ResultWin32 {
    let code = extract_href_code(error.message.as_deref().unwrap_or(""));
    if code == ResultWin32::INVALID_ERROR_CODE {
        ResultWin32(error.hresult)
    } else {
        code
    }
}

/// A value that can be rendered in `KeyValueListToConsoleOutput` the way C#
/// renders `object` property values.
#[derive(Debug, Clone, PartialEq)]
pub enum ConsoleValue {
    /// C# `null`: `StringBuilder.Append((object)null)` appends nothing.
    Null,
    /// C# `string`; newline sequences are flattened to spaces.
    String(String),
    Bool(bool),
    I8(i8),
    U8(u8),
    I16(i16),
    U16(u16),
    I32(i32),
    U32(u32),
    I64(i64),
    U64(u64),
    Isize(isize),
    Usize(usize),
    F32(f32),
    F64(f64),
    Char(char),
    /// Non-IConvertible object formatted through `ToString()` (raw, unsanitised).
    Raw(String),
}

impl ConsoleValue {
    fn to_invariant_string(&self) -> String {
        match self {
            ConsoleValue::Null => String::new(),
            ConsoleValue::String(s) => s.clone(),
            ConsoleValue::Raw(s) => s.clone(),
            ConsoleValue::Bool(v) => {
                if *v {
                    "True".to_owned()
                } else {
                    "False".to_owned()
                }
            }
            ConsoleValue::I8(v) => v.to_string(),
            ConsoleValue::U8(v) => v.to_string(),
            ConsoleValue::I16(v) => v.to_string(),
            ConsoleValue::U16(v) => v.to_string(),
            ConsoleValue::I32(v) => v.to_string(),
            ConsoleValue::U32(v) => v.to_string(),
            ConsoleValue::I64(v) => v.to_string(),
            ConsoleValue::U64(v) => v.to_string(),
            ConsoleValue::Isize(v) => v.to_string(),
            ConsoleValue::Usize(v) => v.to_string(),
            ConsoleValue::F32(v) => format_dotnet_f32(*v),
            ConsoleValue::F64(v) => format_dotnet_f64(*v),
            ConsoleValue::Char(v) => v.to_string(),
        }
    }
}

macro_rules! impl_console_value_from {
    ($variant:ident, $($ty:ty),+) => {
        $(
            impl From<$ty> for ConsoleValue {
                fn from(value: $ty) -> Self {
                    ConsoleValue::$variant(value)
                }
            }
        )+
    };
}

impl_console_value_from!(I8, i8);
impl_console_value_from!(U8, u8);
impl_console_value_from!(I16, i16);
impl_console_value_from!(U16, u16);
impl_console_value_from!(I32, i32);
impl_console_value_from!(U32, u32);
impl_console_value_from!(I64, i64);
impl_console_value_from!(U64, u64);
impl_console_value_from!(Isize, isize);
impl_console_value_from!(Usize, usize);
impl_console_value_from!(F32, f32);
impl_console_value_from!(F64, f64);
impl_console_value_from!(Bool, bool);
impl_console_value_from!(Char, char);

impl From<&str> for ConsoleValue {
    fn from(value: &str) -> Self {
        ConsoleValue::String(value.to_owned())
    }
}

impl From<String> for ConsoleValue {
    fn from(value: String) -> Self {
        ConsoleValue::String(value)
    }
}

impl From<&String> for ConsoleValue {
    fn from(value: &String) -> Self {
        ConsoleValue::String(value.clone())
    }
}

/// Mirrors `double.ToString(CultureInfo.InvariantCulture)` (general format,
/// shortest round-trip, uppercase `E` exponent with a sign and two digits).
fn format_dotnet_f64(value: f64) -> String {
    if value.is_nan() {
        return "NaN".to_owned();
    }
    if value.is_infinite() {
        return if value.is_sign_negative() {
            "-Infinity".to_owned()
        } else {
            "Infinity".to_owned()
        };
    }
    if value == 0.0 {
        return if value.is_sign_negative() {
            "-0".to_owned()
        } else {
            "0".to_owned()
        };
    }

    let scientific = format!("{:e}", value);
    format_general_from_scientific(&scientific).unwrap_or_else(|| value.to_string())
}

/// Mirrors `float.ToString(CultureInfo.InvariantCulture)`.
fn format_dotnet_f32(value: f32) -> String {
    if value.is_nan() {
        return "NaN".to_owned();
    }
    if value.is_infinite() {
        return if value.is_sign_negative() {
            "-Infinity".to_owned()
        } else {
            "Infinity".to_owned()
        };
    }
    if value == 0.0 {
        return if value.is_sign_negative() {
            "-0".to_owned()
        } else {
            "0".to_owned()
        };
    }

    let scientific = format!("{:e}", value);
    format_general_from_scientific(&scientific).unwrap_or_else(|| value.to_string())
}

/// Converts Rust's shortest `{:e}` output (`-1.25e-5`) into .NET general format
/// (`0.0000125` or `-1.25E-05`). Returns `None` if the exponent is malformed.
fn format_general_from_scientific(scientific: &str) -> Option<String> {
    let (mantissa, exponent_part) = scientific.split_once('e')?;
    let exponent: i32 = exponent_part.parse().ok()?;

    let negative = mantissa.starts_with('-');
    let mantissa_abs = mantissa.strip_prefix('-').unwrap_or(mantissa);
    let digits: String = mantissa_abs.chars().filter(|c| *c != '.').collect();
    if digits.is_empty() {
        return None;
    }

    // .NET's general format switches to scientific notation below 1E-04 and
    // from 1E+15 upwards; exponent always carries a sign and at least two digits.
    let mut out = String::new();
    if negative {
        out.push('-');
    }

    if !(-4..15).contains(&exponent) {
        out.push(digits.as_bytes()[0] as char);
        if digits.len() > 1 {
            out.push('.');
            out.push_str(&digits[1..]);
        }
        out.push('E');
        if exponent >= 0 {
            out.push('+');
            out.push_str(&format!("{:02}", exponent));
        } else {
            out.push('-');
            out.push_str(&format!("{:02}", -exponent));
        }
    } else if exponent >= 0 {
        let integer_digits = (exponent + 1) as usize;
        if digits.len() <= integer_digits {
            out.push_str(&digits);
            for _ in digits.len()..integer_digits {
                out.push('0');
            }
        } else {
            out.push_str(&digits[..integer_digits]);
            out.push('.');
            out.push_str(&digits[integer_digits..]);
        }
    } else {
        out.push_str("0.");
        for _ in 0..(-exponent - 1) {
            out.push('0');
        }
        out.push_str(&digits);
    }

    Some(out)
}

/// Errors raised by console formatting helpers where C# would throw.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HelperToolsError {
    /// `Enumerable.Max` on an empty key/value collection throws in C#.
    EmptyPropertyList,
}

impl fmt::Display for HelperToolsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HelperToolsError::EmptyPropertyList => {
                write!(f, "Sequence contains no elements")
            }
        }
    }
}

impl std::error::Error for HelperToolsError {}

/// Trait replacement for the reflection used by `ObjectToConsoleOutput`.
/// Implementors return their public readable properties in display order.
pub trait ConsoleProperties {
    fn console_properties(&self) -> Vec<(String, ConsoleValue)>;
}

/// Convert an object to `PropertyName: Value` lines for writing to the console.
pub fn object_to_console_output<T: ConsoleProperties + ?Sized>(
    obj: &T,
) -> Result<String, HelperToolsError> {
    key_value_list_to_console_output(&obj.console_properties())
}

fn sanitize_console_string(value: &str) -> String {
    // Order matters: CRLF becomes a single space before lone CR/LF are replaced.
    value
        .replace("\r\n", " ")
        .replace(['\n', '\r'], " ")
}

/// Convert key/value pairs to `PropertyName: Value` lines with aligned padding
/// and `\r\n` line endings, matching `StringBuilder.AppendLine` on Windows.
pub fn key_value_list_to_console_output<K>(
    property_key_values: &[(K, ConsoleValue)],
) -> Result<String, HelperToolsError>
where
    K: AsRef<str>,
{
    let Some(max_key_len) = property_key_values
        .iter()
        .map(|(key, _)| key.as_ref().encode_utf16().count())
        .max()
    else {
        return Err(HelperToolsError::EmptyPropertyList);
    };
    let max_len = max_key_len + 2;

    let mut out = String::new();
    for (key, value) in property_key_values {
        let key = key.as_ref();
        let key_len = key.encode_utf16().count();
        out.push_str(key);
        out.push(':');
        for _ in 0..(max_len - key_len) {
            out.push(' ');
        }

        match value {
            ConsoleValue::Null => {}
            ConsoleValue::String(s) => out.push_str(&sanitize_console_string(s)),
            ConsoleValue::Raw(s) => out.push_str(s),
            other => out.push_str(&other.to_invariant_string()),
        }

        out.push_str("\r\n");
    }

    Ok(out)
}
