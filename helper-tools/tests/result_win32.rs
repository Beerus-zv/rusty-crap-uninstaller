use helper_tools::{
    ExceptionInfo, ExceptionKind, ResultCom, ResultWin32, get_system_message, is_error,
    is_success, to_exception,
};

#[test]
fn result_win32_round_trips_known_values() {
    let code = ResultWin32::ERROR_ACCESS_DENIED;
    assert_eq!(code.0, 5);
    assert!(code.is_defined());
    assert_eq!(code.name(), "ERROR_ACCESS_DENIED");
    assert_eq!(code.to_string(), "ERROR_ACCESS_DENIED");
    assert_eq!(ResultWin32::from_i32(5), Some(code));
    assert_eq!(i32::from(code), 5);

    let timeout = ResultWin32::WAIT_TIMEOUT;
    assert_eq!(timeout.0, 258);
    assert_eq!(ResultWin32::from_i32(258), Some(timeout));
    assert_eq!(timeout.name(), "WAIT_TIMEOUT");

    let success = ResultWin32::ERROR_SUCCESS;
    assert_eq!(success.0, 0);
    assert!(success.is_defined());
    assert_eq!(success.name(), "ERROR_SUCCESS");
}

#[test]
fn result_win32_undefined_values() {
    let code = ResultWin32(0x7FFF_FFFF);
    assert!(!code.is_defined());
    assert_eq!(ResultWin32::from_i32(0x7FFF_FFFF), None);
    // Enum.ToString() on an undefined value returns its decimal representation.
    assert_eq!(code.name(), "2147483647");
    assert_eq!(code.to_string(), "2147483647");

    let unlisted_negative = ResultWin32(-123456789);
    assert!(!unlisted_negative.is_defined());
    assert_eq!(unlisted_negative.name(), "-123456789");
}

#[test]
fn result_win32_identifier_aliases_share_value_and_first_name_wins() {
    assert_eq!(ResultWin32::DNS_ERROR_NO_MEMORY, ResultWin32::ERROR_OUTOFMEMORY);
    assert_eq!(ResultWin32::DNS_ERROR_NO_MEMORY.0, 14);
    assert_eq!(
        ResultWin32::DNS_ERROR_INVALID_NAME,
        ResultWin32::ERROR_INVALID_NAME
    );
    assert_eq!(
        ResultWin32::DNS_ERROR_INVALID_DATA,
        ResultWin32::ERROR_INVALID_DATA
    );

    // The first declared member for value 14 is ERROR_OUTOFMEMORY.
    assert_eq!(ResultWin32(14).name(), "ERROR_OUTOFMEMORY");
    assert_eq!(ResultWin32::DNS_ERROR_NO_MEMORY.name(), "ERROR_OUTOFMEMORY");
}

#[test]
fn result_com_round_trips_and_handles_duplicates() {
    let ok = ResultCom::S_OK;
    assert_eq!(ok.0, 0);
    assert!(ok.is_defined());
    assert_eq!(ok.name(), "S_OK");
    assert_eq!(ResultCom::from_i32(0), Some(ok));

    let fail = ResultCom::E_FAIL;
    assert!(fail.0 < 0);
    assert!(fail.is_defined());
    assert_eq!(fail.name(), "E_FAIL");

    // Duplicate values share the numeric value; the first declared name is used
    // by the lookup table.
    assert_eq!(ResultCom::SEC_E_NO_SPM, ResultCom::SEC_E_INTERNAL_ERROR);
    assert_eq!(
        ResultCom::SEC_E_NO_SPM.name(),
        "SEC_E_INTERNAL_ERROR"
    );
    assert_eq!(
        ResultCom::SEC_E_NOT_SUPPORTED,
        ResultCom::SEC_E_UNSUPPORTED_FUNCTION
    );
    assert_eq!(
        ResultCom::SEC_E_NOT_SUPPORTED.name(),
        "SEC_E_UNSUPPORTED_FUNCTION"
    );

    let undefined = ResultCom(123_456_789);
    assert!(!undefined.is_defined());
    assert_eq!(ResultCom::from_i32(123_456_789), None);
    assert_eq!(undefined.name(), "123456789");
}

#[test]
fn result_com_error_and_success_checks() {
    assert!(ResultCom::S_OK.is_success());
    assert!(!ResultCom::S_OK.is_error());
    assert!(is_success(ResultCom::S_OK));
    assert!(!is_error(ResultCom::S_OK));

    assert!(ResultCom::E_FAIL.is_error());
    assert!(!ResultCom::E_FAIL.is_success());
    assert!(is_error(ResultCom::E_FAIL));
    assert!(!is_success(ResultCom::E_FAIL));

    assert_eq!(ResultCom::E_FAIL.0, -2147483640);
}

fn mapped(code: ResultWin32) -> ExceptionInfo {
    to_exception(code, None, false)
}

fn assert_kind(code: ResultWin32, kind: ExceptionKind, hresult: i32) {
    let error = mapped(code);
    assert_eq!(error.kind, kind, "kind for {code}");
    assert_eq!(error.hresult, hresult, "hresult for {code}");
    // With no system message requested and no additional message, the message is
    // the enum member name.
    assert_eq!(error.message.as_deref(), Some(code.name().as_str()));
    assert_eq!(
        error.to_dotnet_string(),
        format!("{}: {}", kind.type_name(), code.name())
    );
}

#[test]
fn to_exception_invalid_operation_mapping() {
    for code in [
        ResultWin32::ERROR_BAD_ENVIRONMENT,
        ResultWin32::ERROR_INVALID_FUNCTION,
    ] {
        assert_kind(code, ExceptionKind::InvalidOperation, 0x8013_1509u32 as i32);
    }
    assert_eq!(
        mapped(ResultWin32::ERROR_BAD_ENVIRONMENT).to_dotnet_string(),
        "System.InvalidOperationException: ERROR_BAD_ENVIRONMENT"
    );
}

#[test]
fn to_exception_each_specific_mapping() {
    assert_kind(
        ResultWin32::ERROR_INVALID_DATA,
        ExceptionKind::InvalidData,
        0x8013_1501u32 as i32,
    );
    assert_kind(
        ResultWin32::ERROR_FILE_NOT_FOUND,
        ExceptionKind::FileNotFound,
        0x8007_0002u32 as i32,
    );
    assert_kind(
        ResultWin32::ERROR_PATH_NOT_FOUND,
        ExceptionKind::FileNotFound,
        0x8007_0002u32 as i32,
    );
    assert_kind(
        ResultWin32::ERROR_NOT_ENOUGH_MEMORY,
        ExceptionKind::InsufficientMemory,
        0x8013_153Du32 as i32,
    );
    assert_kind(
        ResultWin32::ERROR_NOT_ENOUGH_SERVER_MEMORY,
        ExceptionKind::InsufficientMemory,
        0x8013_153Du32 as i32,
    );
    for code in [
        ResultWin32::ERROR_INVALID_PARAMETER,
        ResultWin32::ERROR_DIRECTORY,
        ResultWin32::ERROR_UNKNOWN_PROPERTY,
        ResultWin32::ERROR_UNKNOWN_PRODUCT,
        ResultWin32::ERROR_UNKNOWN_FEATURE,
        ResultWin32::ERROR_UNKNOWN_COMPONENT,
    ] {
        assert_kind(code, ExceptionKind::Argument, 0x8007_0057u32 as i32);
    }
    assert_kind(
        ResultWin32::ERROR_INSTALL_USEREXIT,
        ExceptionKind::OperationCanceled,
        0x8013_153Bu32 as i32,
    );
    assert_kind(
        ResultWin32::ERROR_CALL_NOT_IMPLEMENTED,
        ExceptionKind::NotImplemented,
        0x8000_4001u32 as i32,
    );
    assert_kind(
        ResultWin32::WAIT_TIMEOUT,
        ExceptionKind::Timeout,
        0x8013_1505u32 as i32,
    );
    assert_kind(
        ResultWin32::ERROR_SEM_TIMEOUT,
        ExceptionKind::Timeout,
        0x8013_1505u32 as i32,
    );

    let missing = mapped(ResultWin32::ERROR_FILE_NOT_FOUND);
    assert_eq!(missing.kind.type_name(), "System.IO.FileNotFoundException");
    assert_eq!(
        missing.to_dotnet_string(),
        "System.IO.FileNotFoundException: ERROR_FILE_NOT_FOUND"
    );
}

#[test]
fn to_exception_access_denied_has_no_message() {
    for code in [
        ResultWin32::ERROR_ACCESS_DENIED,
        ResultWin32::ERROR_NETWORK_ACCESS_DENIED,
    ] {
        let error = to_exception(code, Some("ignored extra"), true);
        assert_eq!(error.kind, ExceptionKind::UnauthorizedAccess);
        assert_eq!(error.message, None);
        assert_eq!(error.hresult, 0x8007_0005u32 as i32);
        assert_eq!(
            error.to_dotnet_string(),
            "System.UnauthorizedAccessException"
        );
    }
}

#[test]
fn to_exception_default_is_io_with_input_hresult() {
    let error = mapped(ResultWin32::ERROR_IO_PENDING);
    assert_eq!(error.kind, ExceptionKind::Io);
    assert_eq!(error.kind.type_name(), "System.IO.IOException");
    assert_eq!(error.hresult, 997);
    assert_eq!(error.message.as_deref(), Some("ERROR_IO_PENDING"));
    assert_eq!(
        error.to_dotnet_string(),
        "System.IO.IOException: ERROR_IO_PENDING"
    );

    // Undefined codes also land in the default arm and keep their raw value.
    let undefined = mapped(ResultWin32(0x7FFF_FFFF));
    assert_eq!(undefined.kind, ExceptionKind::Io);
    assert_eq!(undefined.hresult, 0x7FFF_FFFF);
    assert_eq!(undefined.message.as_deref(), Some("2147483647"));
}

#[test]
fn to_exception_appends_additional_message_when_not_whitespace() {
    let error = to_exception(
        ResultWin32::ERROR_FILE_NOT_FOUND,
        Some("while opening the catalog"),
        false,
    );
    assert_eq!(
        error.message.as_deref(),
        Some("ERROR_FILE_NOT_FOUND | while opening the catalog")
    );

    for ignored in [None, Some(""), Some("   \t\r\n")] {
        let error = to_exception(ResultWin32::ERROR_FILE_NOT_FOUND, ignored, false);
        assert_eq!(error.message.as_deref(), Some("ERROR_FILE_NOT_FOUND"));
    }
}

#[test]
fn to_exception_includes_system_message() {
    let system = get_system_message(ResultWin32::ERROR_FILE_NOT_FOUND)
        .expect("Windows provides a message for ERROR_FILE_NOT_FOUND");
    assert!(!system.trim().is_empty());

    let error = to_exception(ResultWin32::ERROR_FILE_NOT_FOUND, None, true);
    assert_eq!(
        error.message.as_deref(),
        Some(format!("ERROR_FILE_NOT_FOUND | {system}").as_str())
    );

    let with_extra = to_exception(
        ResultWin32::ERROR_FILE_NOT_FOUND,
        Some("context"),
        true,
    );
    assert_eq!(
        with_extra.message.as_deref(),
        Some(format!("ERROR_FILE_NOT_FOUND | {system} | context").as_str())
    );
}

#[test]
fn to_exception_method_matches_free_function() {
    let code = ResultWin32::ERROR_INVALID_PARAMETER;
    assert_eq!(
        code.to_exception(Some("bad argument"), false),
        to_exception(code, Some("bad argument"), false)
    );
    assert_eq!(
        code.get_system_message(),
        get_system_message(code)
    );
}

#[test]
fn exception_info_without_message_prints_only_type_name() {
    let info = ExceptionInfo {
        kind: ExceptionKind::UnauthorizedAccess,
        message: None,
        hresult: 0x8007_0005u32 as i32,
    };
    assert_eq!(info.to_string(), "System.UnauthorizedAccessException");
    assert_eq!(
        info.to_dotnet_string(),
        "System.UnauthorizedAccessException"
    );

    let empty = ExceptionInfo {
        kind: ExceptionKind::Io,
        message: Some(String::new()),
        hresult: 0,
    };
    assert_eq!(empty.to_dotnet_string(), "System.IO.IOException");
}
