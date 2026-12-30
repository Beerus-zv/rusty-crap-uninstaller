//! Port of `StoreAppHelper.AppManager` (`AppManager.cs`).
//!
//! Talks to the WinRT package deployment API directly through the `windows`
//! crate: `PackageManager`, `Package`, `StorageFolder.Path`, and
//! `shlwapi!SHLoadIndirectString` for PRI resource lookups.

use std::fs;
use std::path::Path;
use std::sync::mpsc;

use helper_tools::{ExceptionInfo, ExceptionKind, write_exception_to_log};
use windows::ApplicationModel::{Package, PackageSignatureKind};
use windows::Management::Deployment::{
    DeploymentProgress, DeploymentResult, PackageManager, PackageTypes,
};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows::Win32::Security::{GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::Win32::UI::Shell::SHLoadIndirectString;
use windows::core::{HSTRING, PCWSTR};
use windows_future::{AsyncOperationWithProgressCompletedHandler, AsyncStatus};

use crate::app::App;
use crate::manifest::{self, ManifestProperties};
use crate::paths::{change_extension, combine};

const COR_E_IO: i32 = 0x8013_1620u32 as i32;
const COR_E_OPERATIONCANCELED: i32 = 0x8013_153Bu32 as i32;

/// Runtime failures surfaced to `Program`, split the same way as the C#
/// `catch (IOException)` and `catch (Exception)` blocks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ManagerError {
    Io(ExceptionInfo),
    Other(ExceptionInfo),
}

fn winrt_error(error: windows::core::Error) -> ExceptionInfo {
    ExceptionInfo {
        kind: ExceptionKind::InvalidOperation,
        message: Some(error.message()),
        hresult: error.code().0,
    }
}

fn other(error: windows::core::Error) -> ManagerError {
    ManagerError::Other(winrt_error(error))
}

fn log_exception(exception: &ExceptionInfo) {
    let _ = write_exception_to_log(exception);
}

/// Returns the current user's SID string, matching `WindowsIdentity.GetCurrent().User?.Value`.
fn current_user_sid() -> Option<String> {
    // 64 u64s = 512 bytes, enough for TOKEN_USER plus the largest SID (68 bytes)
    // and 8-byte aligned for the TOKEN_USER pointer member.
    let mut buffer = [0u64; 64];
    let mut returned_length = 0u32;
    // SAFETY: every handle is closed before returning, the buffer is aligned and
    // large enough for TOKEN_USER plus a maximum-length SID, and the returned
    // pointer is freed with LocalFree after copying the string.
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).ok()?;
        let result = GetTokenInformation(
            token,
            TokenUser,
            Some(buffer.as_mut_ptr().cast()),
            (buffer.len() * size_of::<u64>()) as u32,
            &mut returned_length,
        );
        let _ = CloseHandle(token);
        result.ok()?;

        let token_user = &*(buffer.as_ptr() as *const TOKEN_USER);
        let mut sid_string = windows::core::PWSTR(std::ptr::null_mut());
        ConvertSidToStringSidW(token_user.User.Sid, &mut sid_string).ok()?;
        let text = sid_string.to_string().ok();
        let _ = LocalFree(Some(HLOCAL(sid_string.0.cast())));
        text
    }
}

fn current_user_security_id() -> HSTRING {
    match current_user_sid() {
        Some(sid) => HSTRING::from(sid),
        None => HSTRING::new(),
    }
}

/// Port of `AppManager.QueryApps`.
pub fn query_apps() -> Result<Vec<App>, ManagerError> {
    let package_manager = PackageManager::new().map_err(other)?;
    let user_security_id = current_user_security_id();
    let packages = package_manager
        .FindPackagesByUserSecurityIdWithPackageTypes(&user_security_id, PackageTypes::Main)
        .map_err(other)?;
    let iterator = packages.First().map_err(other)?;

    let mut apps = Vec::new();
    loop {
        if !iterator.HasCurrent().map_err(other)? {
            break;
        }
        let package = iterator.Current().map_err(other)?;

        let status = package.Status().map_err(other)?;
        let skip = status.Disabled().map_err(other)? || status.NotAvailable().map_err(other)?;
        if !skip
            && let Some(app) = try_create_app_from_package(&package)
        {
            apps.push(app);
        }

        if !iterator.MoveNext().map_err(other)? {
            break;
        }
    }
    Ok(apps)
}

fn manifest_error(message: &str) -> ExceptionInfo {
    ExceptionInfo {
        kind: ExceptionKind::InvalidData,
        message: Some(message.to_string()),
        hresult: COR_E_IO,
    }
}

fn argument_null_exception() -> ExceptionInfo {
    ExceptionInfo {
        kind: ExceptionKind::Argument,
        message: Some(
            "Value cannot be null.\r\nParameter name: path2".to_string(),
        ),
        hresult: 0x8007_0057u32 as i32,
    }
}

fn try_create_app_from_package(package: &Package) -> Option<App> {
    let manifest_contents = try_get_app_manifest(package)?;
    match build_app_from_manifest(package, &manifest_contents) {
        Ok(app) => Some(app),
        Err(exception) => {
            log_exception(&exception);
            None
        }
    }
}

fn build_app_from_manifest(package: &Package, manifest_contents: &str) -> Result<App, ExceptionInfo> {
    let package_id = package.Id().map_err(winrt_error)?;
    let install_path = package
        .InstalledLocation()
        .map_err(winrt_error)?
        .Path()
        .map_err(winrt_error)?
        .to_string_lossy();
    let effective_path = package
        .EffectiveLocation()
        .map_err(winrt_error)?
        .Path()
        .map_err(winrt_error)?
        .to_string_lossy();
    let external_path = if effective_path.eq_ignore_ascii_case(&install_path) {
        None
    } else {
        Some(effective_path)
    };

    let properties: ManifestProperties =
        manifest::parse_manifest(manifest_contents).map_err(|e| manifest_error(e.message()))?;
    let package_name = package_id.Name().map_err(winrt_error)?.to_string_lossy();

    let display_name_res = properties.display_name.as_deref();
    let display_name_extracted = extract_display_name(&install_path, &package_name, display_name_res)
        .or_else(|| {
            external_path
                .as_deref()
                .and_then(|dir| extract_display_name(dir, &package_name, display_name_res))
        });

    // `Path.Combine(appDir, null)` throws ArgumentNullException in the
    // C# ExtractDisplayIcon call when the manifest has no Logo text node;
    // the outer SystemException catch turns that into a dropped package.
    let Some(logo_res) = properties.logo.as_deref() else {
        return Err(argument_null_exception());
    };
    let logo_path_extracted = match extract_display_icon(&install_path, logo_res) {
        Some(path) => Some(path),
        None => external_path
            .as_deref()
            .and_then(|dir| extract_display_icon(dir, logo_res)),
    };

    let publisher_res = properties.publisher_display_name.as_deref();
    let publisher_extracted = extract_display_name(&install_path, &package_name, publisher_res)
        .or_else(|| {
            external_path
                .as_deref()
                .and_then(|dir| extract_display_name(dir, &package_name, publisher_res))
        });

    let package_display_name = package.DisplayName().map_err(winrt_error)?.to_string_lossy();
    let display_name_final = match first_valid_name(&[
        display_name_extracted,
        display_name_res.map(str::to_string),
        Some(package_display_name),
    ]) {
        Some(name) => Some(name),
        None => Some(
            package
                .InstalledLocation()
                .map_err(winrt_error)?
                .DisplayName()
                .map_err(winrt_error)?
                .to_string_lossy(),
        ),
    };

    let package_publisher_display_name = package
        .PublisherDisplayName()
        .map_err(winrt_error)?
        .to_string_lossy();
    let publisher_final = first_valid_name(&[
        publisher_extracted,
        Some(package_publisher_display_name),
    ])
    .unwrap_or_default();

    let full_name = package_id.FullName().map_err(winrt_error)?.to_string_lossy();
    let is_protected =
        package.SignatureKind().map_err(winrt_error)? == PackageSignatureKind::System;

    Ok(App::new(
        full_name,
        display_name_final,
        publisher_final,
        logo_path_extracted,
        install_path,
        is_protected,
    ))
}

/// Port of `AppManager.FirstValidName`.
fn first_valid_name(names: &[Option<String>]) -> Option<String> {
    names
        .iter()
        .flatten()
        .find(|name| !name.is_empty() && !name.starts_with("ms-resource:"))
        .cloned()
}

/// Port of `AppManager.TryGetAppManifest`.
fn try_get_app_manifest(package: &Package) -> Option<String> {
    let result = (|| -> Result<Option<String>, ExceptionInfo> {
        let dir = package
            .InstalledLocation()
            .map_err(winrt_error)?
            .Path()
            .map_err(winrt_error)?
            .to_string_lossy();
        let file = combine(&dir, "AppxManifest.xml");
        let path = Path::new(&file);
        if !path.is_file() {
            return Ok(None);
        }
        let contents = read_all_text(path).map_err(|error| ExceptionInfo {
            kind: ExceptionKind::Io,
            message: Some(error.to_string()),
            hresult: COR_E_IO,
        })?;
        Ok(if contents.trim().is_empty() {
            None
        } else {
            Some(contents)
        })
    })();

    match result {
        Ok(contents) => contents,
        Err(exception) => {
            log_exception(&exception);
            None
        }
    }
}

/// Approximates `File.ReadAllText`: BOM-detected UTF-8/UTF-16, UTF-8 otherwise.
fn read_all_text(path: &Path) -> std::io::Result<String> {
    let bytes = fs::read(path)?;
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return Ok(String::from_utf8_lossy(&bytes[3..]).into_owned());
    }
    if bytes.starts_with(&[0xFF, 0xFE]) {
        let units: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect();
        return Ok(String::from_utf16_lossy(&units));
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        let units: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|pair| u16::from_be_bytes([pair[0], pair[1]]))
            .collect();
        return Ok(String::from_utf16_lossy(&units));
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Port of `AppManager.ExtractDisplayIcon`.
fn extract_display_icon(app_dir: &str, icon_dir: &str) -> Option<String> {
    let logo = combine(app_dir, icon_dir);
    if Path::new(&logo).is_file() {
        return Some(logo);
    }

    let changed = change_extension(&logo, "scale-100.png");
    let logo = combine(app_dir, &changed);
    if Path::new(&logo).is_file() {
        return Some(logo);
    }

    let localized = combine(&combine(app_dir, "en-us"), icon_dir);
    let changed = change_extension(&localized, "scale-100.png");
    let localized = combine(app_dir, &changed);
    if Path::new(&localized).is_file() {
        Some(localized)
    } else {
        None
    }
}

/// Port of `AppManager.NativeMethods.ExtractStringFromPriFile`.
fn extract_string_from_pri_file(path_to_pri: &str, resource_key: &str) -> String {
    let source = format!("@{{{path_to_pri}? {resource_key}}}");
    let wide: Vec<u16> = source.encode_utf16().chain(std::iter::once(0)).collect();
    let mut out = [0u16; 1024];
    // SAFETY: `wide` is NUL-terminated and lives for the call; `out` is a
    // writable buffer whose length is passed to SHLoadIndirectString via the slice.
    let result = unsafe { SHLoadIndirectString(PCWSTR(wide.as_ptr()), &mut out, None) };
    if result.is_err() {
        return String::new();
    }
    let length = out.iter().position(|&unit| unit == 0).unwrap_or(out.len());
    String::from_utf16_lossy(&out[..length])
}

struct ParsedUri {
    last_segment: String,
    skip_first: String,
}

/// Subset of `new Uri(value, UriKind.Absolute)` + `Segments` needed for
/// `ms-resource:` values found in Appx manifests.
fn parse_absolute_uri(value: &str) -> Option<ParsedUri> {
    let colon = value.find(':')?;
    if colon == 0 {
        return None;
    }
    let scheme = &value[..colon];
    let mut scheme_chars = scheme.chars();
    let first = scheme_chars.next()?;
    if !first.is_ascii_alphabetic() {
        return None;
    }
    if !scheme_chars.all(|c| c.is_ascii_alphanumeric() || c == '+' || c == '-' || c == '.') {
        return None;
    }

    let rest = &value[colon + 1..];
    let (path_part, has_authority) = match rest.strip_prefix("//") {
        Some(after) => match after.find('/') {
            Some(index) => (&after[index..], true),
            None => ("", true),
        },
        None => (rest, false),
    };

    let pieces: Vec<&str> = path_part.split('/').filter(|piece| !piece.is_empty()).collect();
    let last_segment = pieces.last().copied().unwrap_or("").to_string();
    let skip_first = if has_authority {
        pieces.join("/")
    } else if pieces.len() > 1 {
        pieces[1..].join("/")
    } else {
        String::new()
    };
    Some(ParsedUri {
        last_segment,
        skip_first,
    })
}

/// Port of `AppManager.ExtractDisplayName`.
fn extract_display_name(app_dir: &str, package_name: &str, display_name: Option<&str>) -> Option<String> {
    let display_name = display_name?;
    let Some(uri) = parse_absolute_uri(display_name) else {
        return Some(display_name.to_string());
    };

    let pri_path = combine(app_dir, "resources.pri");
    let resource = format!("ms-resource://{package_name}/resources/{}", uri.last_segment);
    let name = extract_string_from_pri_file(&pri_path, &resource);
    let trimmed = name.trim();
    if !trimmed.is_empty() {
        return Some(trimmed.to_string());
    }

    let resource = format!("ms-resource://{package_name}/{}", uri.skip_first);
    let name = extract_string_from_pri_file(&pri_path, &resource);
    let trimmed = name.trim();
    if !trimmed.is_empty() {
        return Some(trimmed.to_string());
    }

    let name = extract_string_from_pri_file(&pri_path, display_name);
    let trimmed = name.trim();
    if !trimmed.is_empty() {
        return Some(trimmed.to_string());
    }

    None
}

/// Port of `AppManager.UninstallApp`.
pub fn uninstall_app(full_name: &str) -> Result<(), ManagerError> {
    let package_manager = PackageManager::new().map_err(other)?;
    let deployment_operation = package_manager
        .RemovePackageAsync(&HSTRING::from(full_name))
        .map_err(other)?;

    // The C# `Completed += ...; WaitOne()` pair blocks until the deployment
    // operation finishes. The channel is the ManualResetEvent: the handler
    // fires once (immediately if already complete) and `recv` blocks until then.
    let (sender, receiver) = mpsc::channel::<()>();
    let completed =
        AsyncOperationWithProgressCompletedHandler::<DeploymentResult, DeploymentProgress>::new(
            move |_sender, _status| {
                let _ = sender.send(());
                Ok(())
            },
        );
    deployment_operation
        .SetCompleted(&completed)
        .map_err(other)?;

    helper_tools::console::write_line(&format!("Uninstalling \"{full_name}\""));

    // The handler keeps `sender` alive for the lifetime of the operation, so a
    // receive error means the operation reference was already torn down.
    let _ = receiver.recv();

    let status = deployment_operation.Status().map_err(other)?;
    let error_code = deployment_operation.ErrorCode().map_err(other)?;

    if status == AsyncStatus::Error {
        let deployment_result = deployment_operation.GetResults().map_err(other)?;
        helper_tools::console::write_line(&format!("Error code: {error_code}"));
        let error_text = deployment_result
            .ErrorText()
            .map_err(other)?
            .to_string_lossy();
        helper_tools::console::write_line(&format!("Error text: {error_text}"));
        return Err(ManagerError::Io(ExceptionInfo {
            kind: ExceptionKind::Io,
            message: Some(error_text),
            hresult: COR_E_IO,
        }));
    }

    if status == AsyncStatus::Canceled {
        helper_tools::console::write_line("Uninstallation was cancelled");
        return Err(ManagerError::Other(ExceptionInfo {
            kind: ExceptionKind::OperationCanceled,
            message: Some("The operation was canceled.".to_string()),
            hresult: COR_E_OPERATIONCANCELED,
        }));
    }

    if status == AsyncStatus::Completed {
        helper_tools::console::write_line("Uninstallation completed successfully");
        return Ok(());
    }

    helper_tools::console::write_line(&format!("Invalid status: {}", async_status_name(status)));
    Err(ManagerError::Io(ExceptionInfo {
        kind: ExceptionKind::Io,
        message: None,
        hresult: COR_E_IO,
    }))
}

fn async_status_name(status: AsyncStatus) -> &'static str {
    if status == AsyncStatus::Started {
        "Started"
    } else if status == AsyncStatus::Completed {
        "Completed"
    } else if status == AsyncStatus::Canceled {
        "Canceled"
    } else if status == AsyncStatus::Error {
        "Error"
    } else {
        "Unknown"
    }
}
