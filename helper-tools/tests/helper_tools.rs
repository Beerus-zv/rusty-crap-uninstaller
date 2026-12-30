use helper_tools::{
    ConsoleProperties, ConsoleValue, ExceptionInfo, ExceptionKind, HelperToolsError,
    extract_href_code, extract_href_code_from_exception, key_value_list_to_console_output,
    object_to_console_output,
};

#[test]
fn extract_href_code_valid_message() {
    let code = extract_href_code("Operation failed with error 0x00000005 while copying.");
    assert_eq!(code, helper_tools::ResultWin32::ERROR_ACCESS_DENIED);
    assert_eq!(code.0, 5);
}

#[test]
fn extract_href_code_uses_only_the_first_eight_digits() {
    // The regex is 0x followed by exactly eight word characters, so a ninth
    // hex digit stays in the message and the first eight are parsed.
    let code = extract_href_code("0x000000050");
    assert_eq!(code, helper_tools::ResultWin32::ERROR_ACCESS_DENIED);
}

#[test]
fn extract_href_code_accepts_lowercase_hex() {
    let code = extract_href_code("code=0x0000000a rest");
    assert_eq!(code, helper_tools::ResultWin32::ERROR_BAD_ENVIRONMENT);
}

#[test]
fn extract_href_code_missing_code_is_invalid() {
    assert_eq!(
        extract_href_code("no hexadecimal code in this message"),
        helper_tools::ResultWin32::INVALID_ERROR_CODE
    );
    // Seven digits after the prefix is not enough for the regex.
    assert_eq!(
        extract_href_code("0x0000000"),
        helper_tools::ResultWin32::INVALID_ERROR_CODE
    );
}

#[test]
fn extract_href_code_unparseable_hex_becomes_error_success() {
    // The regex matches word characters, TryParse fails, errorNumber stays 0,
    // and 0 is the defined ERROR_SUCCESS member.
    let code = extract_href_code("0xZZZZZZZZ");
    assert_eq!(code, helper_tools::ResultWin32::ERROR_SUCCESS);
}

#[test]
fn extract_href_code_undefined_value_is_invalid() {
    let undefined = helper_tools::ResultWin32(0x7FFF_FFFF);
    assert!(!undefined.is_defined());
    assert_eq!(
        extract_href_code("0x7FFFFFFF"),
        helper_tools::ResultWin32::INVALID_ERROR_CODE
    );
}

#[test]
fn extract_href_code_twos_complement_hex() {
    // FFFFFFFF parses to -1 in HexNumber mode, which is INVALID_ERROR_CODE.
    let code = extract_href_code("0xFFFFFFFF");
    assert_eq!(code, helper_tools::ResultWin32::INVALID_ERROR_CODE);
    assert_eq!(code.0, -1);
}

#[test]
fn extract_href_code_from_exception_prefers_message_code() {
    let error = ExceptionInfo {
        kind: ExceptionKind::Io,
        message: Some("Copy failed with 0x00000002 inside".to_owned()),
        hresult: 0x8007_0005u32 as i32,
    };
    assert_eq!(
        extract_href_code_from_exception(&error),
        helper_tools::ResultWin32::ERROR_FILE_NOT_FOUND
    );
}

#[test]
fn extract_href_code_from_exception_falls_back_to_raw_hresult() {
    let error = ExceptionInfo {
        kind: ExceptionKind::Io,
        message: Some("no code here".to_owned()),
        hresult: 0x8007_0005u32 as i32,
    };
    let code = extract_href_code_from_exception(&error);
    assert_eq!(code, helper_tools::ResultWin32(-2147024891));
    // The HResult is returned as-is even when the value is not a named member.
    assert!(!code.is_defined());

    let undefined_in_message = ExceptionInfo {
        kind: ExceptionKind::Io,
        message: Some("0x7FFFFFFF".to_owned()),
        hresult: 0x8007_0002u32 as i32,
    };
    assert_eq!(
        extract_href_code_from_exception(&undefined_in_message),
        helper_tools::ResultWin32(0x8007_0002u32 as i32)
    );

    let no_message = ExceptionInfo {
        kind: ExceptionKind::Io,
        message: None,
        hresult: -2147024894,
    };
    assert_eq!(
        extract_href_code_from_exception(&no_message),
        helper_tools::ResultWin32(-2147024894)
    );
}

#[test]
fn key_value_output_pads_keys_and_sanitizes_newlines() {
    let pairs = vec![
        ("A".to_owned(), ConsoleValue::String("x\r\ny\nz\r".to_owned())),
        ("Long".to_owned(), ConsoleValue::Bool(true)),
    ];
    let output = key_value_list_to_console_output(&pairs).unwrap();

    // Longest key is 4 UTF-16 units, so max_len = 6.
    // "A" (1) gets 5 spaces, "Long" (4) gets 2 spaces, after the colon.
    // Each newline character becomes one space: CRLF collapses to a single
    // space, the lone LF becomes a space, and the trailing lone CR becomes a
    // trailing space before the line terminator.
    assert_eq!(output, "A:     x y z \r\nLong:  True\r\n");
}

#[test]
fn key_value_output_uses_utf16_length_for_padding() {
    // The emoji is four UTF-8 bytes but two UTF-16 code units (C# Length == 2).
    let pairs = vec![
        ("\u{1F600}".to_owned(), ConsoleValue::I32(1)),
        ("abcd".to_owned(), ConsoleValue::I32(2)),
    ];
    let output = key_value_list_to_console_output(&pairs).unwrap();
    assert_eq!(output, "\u{1F600}:    1\r\nabcd:  2\r\n");
}

#[test]
fn key_value_output_formats_values_with_invariant_style() {
    let pairs = vec![
        ("Int", ConsoleValue::I32(-42)),
        ("Long", ConsoleValue::I64(9_000_000_000)),
        ("UInt", ConsoleValue::U64(18_446_744_073_709_551_615)),
        ("Double", ConsoleValue::F64(1.5)),
        ("Sci", ConsoleValue::F64(1e20)),
        ("Small", ConsoleValue::F64(0.00001)),
        ("Float", ConsoleValue::F32(0.25)),
        ("Bool", ConsoleValue::Bool(false)),
        ("Char", ConsoleValue::Char('Z')),
        ("Null", ConsoleValue::Null),
        ("Raw", ConsoleValue::Raw("line1\nline2".to_owned())),
    ];
    let output = key_value_list_to_console_output(&pairs).unwrap();
    // Longest key is "Double" (6), so max_len = 8 after adding 2: the column
    // after the colon is padded with 8 - key_len spaces.
    let expected = concat!(
        "Int:     -42\r\n",
        "Long:    9000000000\r\n",
        "UInt:    18446744073709551615\r\n",
        "Double:  1.5\r\n",
        "Sci:     1E+20\r\n",
        "Small:   1E-05\r\n",
        "Float:   0.25\r\n",
        "Bool:    False\r\n",
        "Char:    Z\r\n",
        "Null:    \r\n",
        "Raw:     line1\nline2\r\n",
    );
    assert_eq!(output, expected);
}

#[test]
fn key_value_output_special_floats() {
    let pairs = vec![
        ("Nan", ConsoleValue::F64(f64::NAN)),
        ("PosInf", ConsoleValue::F64(f64::INFINITY)),
        ("NegInf", ConsoleValue::F64(f64::NEG_INFINITY)),
        ("NegZero", ConsoleValue::F64(-0.0)),
        ("F32Nan", ConsoleValue::F32(f32::NAN)),
    ];
    let output = key_value_list_to_console_output(&pairs).unwrap();
    // Longest key is "NegZero" (7), max_len = 9.
    assert_eq!(
        output,
        "Nan:      NaN\r\nPosInf:   Infinity\r\nNegInf:   -Infinity\r\nNegZero:  -0\r\nF32Nan:   NaN\r\n"
    );
}

#[test]
fn key_value_output_general_notation_edges() {
    let pairs = vec![
        ("A", ConsoleValue::F64(0.0001)),
        ("B", ConsoleValue::F64(123.0)),
        ("C", ConsoleValue::F64(1e15)),
        ("D", ConsoleValue::F64(1e14)),
        ("E", ConsoleValue::F64(-1.25e-5)),
    ];
    let output = key_value_list_to_console_output(&pairs).unwrap();
    // All keys are one unit long, max_len = 3, so each gets two spaces.
    // .NET general format uses fixed notation for exponent -4..14 and
    // scientific with sign and at least two exponent digits outside that.
    assert_eq!(
        output,
        "A:  0.0001\r\nB:  123\r\nC:  1E+15\r\nD:  100000000000000\r\nE:  -1.25E-05\r\n"
    );
}

#[test]
fn key_value_output_empty_list_is_an_error() {
    let pairs: Vec<(String, ConsoleValue)> = Vec::new();
    let error = key_value_list_to_console_output(&pairs).unwrap_err();
    assert_eq!(error, HelperToolsError::EmptyPropertyList);
    assert_eq!(error.to_string(), "Sequence contains no elements");
}

#[test]
fn key_value_output_errors_on_empty_list_with_references() {
    let pairs: Vec<(&str, ConsoleValue)> = Vec::new();
    assert_eq!(
        key_value_list_to_console_output(&pairs),
        Err(HelperToolsError::EmptyPropertyList)
    );
}

struct Sample {
    name: String,
    count: i32,
}

impl ConsoleProperties for Sample {
    fn console_properties(&self) -> Vec<(String, ConsoleValue)> {
        vec![
            ("Name".to_owned(), ConsoleValue::from(self.name.as_str())),
            ("Count".to_owned(), ConsoleValue::from(self.count)),
        ]
    }
}

#[test]
fn object_output_uses_implemented_properties() {
    let sample = Sample {
        name: "Bulk Crap".to_owned(),
        count: 3,
    };
    let output = object_to_console_output(&sample).unwrap();
    assert_eq!(output, "Name:   Bulk Crap\r\nCount:  3\r\n");
}
