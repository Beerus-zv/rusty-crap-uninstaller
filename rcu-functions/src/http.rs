//! Minimal WinHTTP client used by the update check and the ratings server.
//! Mirrors the synchronous `HttpClient` calls in the original.

use std::time::Duration;

#[cfg(windows)]
use windows::core::PCWSTR;
#[cfg(windows)]
use windows::Win32::Networking::WinHttp::{
    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE, WINHTTP_OPEN_REQUEST_FLAGS,
    WINHTTP_QUERY_LOCATION, WINHTTP_QUERY_STATUS_CODE, WinHttpCloseHandle, WinHttpConnect,
    WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse,
    WinHttpSendRequest, WinHttpSetTimeouts,
};

/// Result of a raw HTTP exchange. `status` is the HTTP status code.
#[derive(Debug, Clone)]
pub struct HttpResponse {
    pub status: u16,
    pub location: Option<String>,
    pub body: Vec<u8>,
}

/// Splits an absolute http(s) URL into (host, port, path-and-query, secure).
pub fn split_url(url: &str) -> Result<(String, u16, String, bool), String> {
    let (secure, rest) = if let Some(rest) = url.strip_prefix("https://") {
        (true, rest)
    } else if let Some(rest) = url.strip_prefix("http://") {
        (false, rest)
    } else {
        return Err(format!("Unsupported URL scheme: {url}"));
    };
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) => (
            h.to_string(),
            p.parse::<u16>()
                .map_err(|_| format!("Invalid port in URL: {url}"))?,
        ),
        None => (
            authority.to_string(),
            if secure { 443 } else { 80 },
        ),
    };
    Ok((host, port, path.to_string(), secure))
}

/// Performs one HTTP request without following redirects.
pub fn request(method: &str, url: &str, body: Option<&[u8]>) -> Result<HttpResponse, String> {
    #[cfg(windows)]
    {
        request_windows(method, url, body)
    }
    #[cfg(not(windows))]
    {
        let _ = (method, url, body);
        Err("HTTP is only implemented on Windows".to_string())
    }
}

/// Follows up to `max_redirects` `Location` headers, returning the final URL.
pub fn resolve_final_url(url: &str) -> Result<Option<String>, String> {
    let mut current = url.to_string();
    for _ in 0..10 {
        let response = request("HEAD", &current, None)?;
        match response.status {
            301 | 302 | 303 | 307 | 308 => match response.location {
                Some(location) if !location.is_empty() => {
                    if location.starts_with("http://") || location.starts_with("https://") {
                        current = location;
                    } else if let Some(rest) = location.strip_prefix('/') {
                        let (host, port, _, secure) = split_url(&current)?;
                        let scheme = if secure { "https" } else { "http" };
                        let host_part = if (secure && port == 443) || (!secure && port == 80) {
                            host
                        } else {
                            format!("{host}:{port}")
                        };
                        current = format!("{scheme}://{host_part}/{rest}");
                    } else {
                        let (host, port, path, secure) = split_url(&current)?;
                        let scheme = if secure { "https" } else { "http" };
                        let host_part = if (secure && port == 443) || (!secure && port == 80) {
                            host
                        } else {
                            format!("{host}:{port}")
                        };
                        let base_dir = match path.rfind('/') {
                            Some(i) => &path[..=i],
                            None => "/",
                        };
                        current = format!("{scheme}://{host_part}{base_dir}{location}");
                    }
                }
                _ => return Ok(Some(current)),
            },
            _ => return Ok(Some(current)),
        }
    }
    Ok(None)
}

#[cfg(windows)]
fn request_windows(method: &str, url: &str, body: Option<&[u8]>) -> Result<HttpResponse, String> {
    let (host, port, path, secure) = split_url(url)?;

    let agent: Vec<u16> = "RustyCrapUninstaller\0".encode_utf16().collect();
    let host: Vec<u16> = host.encode_utf16().chain(std::iter::once(0)).collect();
    let method_wide: Vec<u16> = method.encode_utf16().chain(std::iter::once(0)).collect();
    let path_wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();

    // SAFETY: all pointers are valid for the duration of the call and handles
    // are closed in reverse order before returning.
    unsafe {
        let session = WinHttpOpen(
            PCWSTR(agent.as_ptr()),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR(std::ptr::null()),
            PCWSTR(std::ptr::null()),
            0,
        );
        if session.is_null() {
            return Err("WinHttpOpen failed".to_string());
        }
        let _ = WinHttpSetTimeouts(session, 10_000, 10_000, 10_000, 10_000);

        let connection = WinHttpConnect(session, PCWSTR(host.as_ptr()), port, 0);
        if connection.is_null() {
            let _ = WinHttpCloseHandle(session);
            return Err("WinHttpConnect failed".to_string());
        }

        let flags = WINHTTP_OPEN_REQUEST_FLAGS(if secure { WINHTTP_FLAG_SECURE.0 } else { 0 });
        let request = WinHttpOpenRequest(
            connection,
            PCWSTR(method_wide.as_ptr()),
            PCWSTR(path_wide.as_ptr()),
            PCWSTR(std::ptr::null()),
            PCWSTR(std::ptr::null()),
            std::ptr::null(),
            flags,
        );
        if request.is_null() {
            let _ = WinHttpCloseHandle(connection);
            let _ = WinHttpCloseHandle(session);
            return Err("WinHttpOpenRequest failed".to_string());
        }

        let send_result = match body {
            Some(data) => WinHttpSendRequest(
                request,
                None,
                Some(data.as_ptr() as *const core::ffi::c_void),
                data.len() as u32,
                data.len() as u32,
                0,
            ),
            None => WinHttpSendRequest(request, None, None, 0, 0, 0),
        };
        if send_result.is_err() {
            let _ = WinHttpCloseHandle(request);
            let _ = WinHttpCloseHandle(connection);
            let _ = WinHttpCloseHandle(session);
            return Err("WinHttpSendRequest failed".to_string());
        }

        let response = if WinHttpReceiveResponse(request, std::ptr::null_mut()).is_ok() {
            let status = query_status(request).unwrap_or(0);
            let location = query_header_string(request, WINHTTP_QUERY_LOCATION, Some("Location"))
                .filter(|s| !s.is_empty());
            let mut body_bytes = Vec::new();
            loop {
                let mut buffer = [0u8; 8192];
                let mut read: u32 = 0;
                if WinHttpReadData(
                    request,
                    buffer.as_mut_ptr() as *mut core::ffi::c_void,
                    buffer.len() as u32,
                    &mut read,
                )
                .is_err()
                    || read == 0
                {
                    break;
                }
                body_bytes.extend_from_slice(&buffer[..read as usize]);
            }
            Ok(HttpResponse {
                status,
                location,
                body: body_bytes,
            })
        } else {
            Err("WinHttpReceiveResponse failed".to_string())
        };

        let _ = WinHttpCloseHandle(request);
        let _ = WinHttpCloseHandle(connection);
        let _ = WinHttpCloseHandle(session);
        response
    }
}

#[cfg(windows)]
unsafe fn query_status(request: *mut core::ffi::c_void) -> Option<u16> {
    use windows::Win32::Networking::WinHttp::WINHTTP_QUERY_FLAG_NUMBER;
    unsafe {
        let mut value: u32 = 0;
        let mut len = std::mem::size_of::<u32>() as u32;
        let mut index: u32 = 0;
        WinHttpQueryHeaders(
            request,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR(std::ptr::null()),
            Some(&mut value as *mut u32 as *mut core::ffi::c_void),
            &mut len,
            &mut index,
        )
        .ok()?;
        Some(value as u16)
    }
}

#[cfg(windows)]
unsafe fn query_header_string(
    request: *mut core::ffi::c_void,
    info_level: u32,
    name: Option<&str>,
) -> Option<String> {
    unsafe {
        let wide_name: Vec<u16> = name
            .map(|n| n.encode_utf16().chain(std::iter::once(0)).collect())
            .unwrap_or_default();
        let name_ptr = if wide_name.is_empty() {
            PCWSTR(std::ptr::null())
        } else {
            PCWSTR(wide_name.as_ptr())
        };
        let mut len: u32 = 0;
        let mut index: u32 = 0;
        let _ = WinHttpQueryHeaders(
            request,
            info_level,
            name_ptr,
            None,
            &mut len,
            &mut index,
        );
        if len == 0 {
            return None;
        }
        let mut buffer = vec![0u16; (len as usize / 2) + 1];
        index = 0;
        let mut len = (buffer.len() * 2) as u32;
        WinHttpQueryHeaders(
            request,
            info_level,
            name_ptr,
            Some(buffer.as_mut_ptr() as *mut core::ffi::c_void),
            &mut len,
            &mut index,
        )
        .ok()?;
        let units = (len as usize / 2).min(buffer.len());
        while buffer.last() == Some(&0) {
            buffer.pop();
        }
        Some(String::from_utf16_lossy(&buffer[..units.min(buffer.len())]))
    }
}

/// Timeout helper value reused by callers that only need the constant.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(10);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_urls() {
        assert_eq!(
            split_url("https://github.com/Klocman/Bulk-Crap-Uninstaller/releases/latest").unwrap(),
            (
                "github.com".to_string(),
                443,
                "/Klocman/Bulk-Crap-Uninstaller/releases/latest".to_string(),
                true
            )
        );
        assert_eq!(
            split_url("http://bugsklocman.ddns.net:7721/GetAverageRatingsComp").unwrap(),
            (
                "bugsklocman.ddns.net".to_string(),
                7721,
                "/GetAverageRatingsComp".to_string(),
                false
            )
        );
        assert!(split_url("ftp://x/y").is_err());
    }
}
