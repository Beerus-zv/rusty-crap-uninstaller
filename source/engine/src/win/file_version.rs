//! `System.Diagnostics.FileVersionInfo.GetVersionInfo` equivalent built on
//! `version.dll` via the `windows` crate, matching .NET 8 semantics.

use std::io;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FileVersionInfo {
    pub company_name: Option<String>,
    pub file_description: Option<String>,
    pub product_name: Option<String>,
    pub product_version: Option<String>,
    pub file_version: Option<String>,
    pub comments: Option<String>,
    pub internal_name: Option<String>,
    pub original_filename: Option<String>,
    pub legal_copyright: Option<String>,
    pub legal_trademarks: Option<String>,
    pub language: Option<String>,
    pub file_major: i32,
    pub file_minor: i32,
    pub file_build: i32,
    pub file_private: i32,
    pub product_major: i32,
    pub product_minor: i32,
    pub product_build: i32,
    pub product_private: i32,
}

impl FileVersionInfo {
    pub fn company_name_trimmed(&self) -> Option<String> {
        self.company_name.as_deref().map(str::trim).map(str::to_string)
    }
}

/// Code pages .NET 8 tries after the first `VarFileInfo\Translation` pair.
const FALLBACK_CODE_PAGES: [&str; 3] = ["040904B0", "040904E4", "04090000"];

#[cfg(windows)]
pub fn get_version_info(path: &str) -> io::Result<FileVersionInfo> {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::Storage::FileSystem::{
        GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
    };

    let wide: Vec<u16> = std::ffi::OsStr::new(path)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    let size = unsafe { GetFileVersionInfoSizeW(windows::core::PCWSTR(wide.as_ptr()), None) };
    if size == 0 {
        return Err(io::Error::last_os_error());
    }
    let mut buffer = vec![0u8; size as usize];
    unsafe {
        GetFileVersionInfoW(
            windows::core::PCWSTR(wide.as_ptr()),
            None,
            size,
            buffer.as_mut_ptr() as *mut _,
        )
    }
    .map_err(|e| io::Error::other(e.to_string()))?;

    // Win32 `VerQueryValueW` reports `puLen` in wide characters for string
    // values and in bytes for binary values (e.g. `\VarFileInfo\Translation`,
    // `\`). Copy accordingly.
    let query = |subblock: &str, wide_text: bool| -> Option<Vec<u8>> {
        let sub_wide: Vec<u16> = subblock.encode_utf16().chain(std::iter::once(0)).collect();
        let mut ptr: *mut core::ffi::c_void = std::ptr::null_mut();
        let mut len: u32 = 0;
        let ok = unsafe {
            VerQueryValueW(
                buffer.as_ptr() as *const _,
                windows::core::PCWSTR(sub_wide.as_ptr()),
                &mut ptr,
                &mut len,
            )
        };
        if !ok.as_bool() || ptr.is_null() || len == 0 {
            return None;
        }
        let byte_len = if wide_text {
            (len as usize).saturating_mul(2)
        } else {
            len as usize
        };
        if byte_len == 0 || byte_len > buffer.len() {
            return None;
        }
        Some(unsafe { std::slice::from_raw_parts(ptr as *const u8, byte_len) }.to_vec())
    };

    let read_string = |codepage: &str, name: &str| -> Option<String> {
        let sub = format!("\\StringFileInfo\\{codepage}\\{name}");
        let data = query(&sub, true)?;
        let units: Vec<u16> = data
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        let end = units.iter().position(|&u| u == 0).unwrap_or(units.len());
        if end == 0 {
            return None;
        }
        Some(String::from_utf16_lossy(&units[..end]))
    };

    // `.NET FileVersionInfo.GetVersionInfo`: first translation pair is the
    // primary code page. A block is only accepted when its `FileVersion`
    // string is non-empty; otherwise the fixed fallback list is tried in
    // order, and if none matches every string field stays empty.
    let mut candidates: Vec<String> = Vec::with_capacity(4);
    let mut language: Option<String> = None;
    if let Some(trans) = query("\\VarFileInfo\\Translation", false) {
        if trans.len() >= 4 {
            let lang = u16::from_le_bytes([trans[0], trans[1]]);
            let codepage = u16::from_le_bytes([trans[2], trans[3]]);
            let id = format!("{lang:04X}{codepage:04X}");
            language = Some(id.clone());
            candidates.push(id);
        }
    }

    // Fixed file info: VS_FIXEDFILEINFO at "\" (13 DWORDs).
    let (mut fmaj, mut fmin, mut fbuild, mut fpriv) = (0i32, 0i32, 0i32, 0i32);
    let (mut pmaj, mut pmin, mut pbuild, mut ppriv) = (0i32, 0i32, 0i32, 0i32);
    if let Some(fixed) = query("\\", false) {
        if fixed.len() >= 52 {
            let dword = |i: usize| u32::from_le_bytes(fixed[i * 4..i * 4 + 4].try_into().unwrap());
            if dword(0) == 0xFEEF04BD {
                let fms = dword(2);
                let fls = dword(3);
                let pms = dword(4);
                let pls = dword(5);
                fmaj = (fms >> 16) as i32;
                fmin = (fms & 0xFFFF) as i32;
                fbuild = (fls >> 16) as i32;
                fpriv = (fls & 0xFFFF) as i32;
                pmaj = (pms >> 16) as i32;
                pmin = (pms & 0xFFFF) as i32;
                pbuild = (pls >> 16) as i32;
                ppriv = (pls & 0xFFFF) as i32;
            }
        }
    }
    for fallback in FALLBACK_CODE_PAGES {
        if !candidates.iter().any(|c| c.eq_ignore_ascii_case(fallback)) {
            candidates.push(fallback.to_string());
        }
    }

    for codepage in &candidates {
        let Some(file_version) = read_string(codepage, "FileVersion") else {
            continue;
        };
        if file_version.is_empty() {
            continue;
        }
        return Ok(FileVersionInfo {
            company_name: read_string(codepage, "CompanyName"),
            file_description: read_string(codepage, "FileDescription"),
            product_name: read_string(codepage, "ProductName"),
            product_version: read_string(codepage, "ProductVersion"),
            file_version: Some(file_version),
            comments: read_string(codepage, "Comments"),
            internal_name: read_string(codepage, "InternalName"),
            original_filename: read_string(codepage, "OriginalFilename"),
            legal_copyright: read_string(codepage, "LegalCopyright"),
            legal_trademarks: read_string(codepage, "LegalTrademarks"),
            language: language.clone(),
            file_major: fmaj,
            file_minor: fmin,
            file_build: fbuild,
            file_private: fpriv,
            product_major: pmaj,
            product_minor: pmin,
            product_build: pbuild,
            product_private: ppriv,
        });
    }

    Ok(FileVersionInfo::default())
}

#[cfg(not(windows))]
pub fn get_version_info(_path: &str) -> io::Result<FileVersionInfo> {
    Err(io::Error::other("unsupported"))
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn falls_back_to_english_unicode_codepage() {
        // PilotshubApp.exe declares translation 0000 04B0 but stores strings
        // under 040904B0. .NET 8 falls back and accepts the 0409 block.
        let path = "C:\\Program Files\\WindowsApps\\Microsoft.WindowsFeedbackHub_1.2401.20253.0_x64__8wekyb3d8bbwe\\PilotshubApp.exe";
        if !std::path::Path::new(path).exists() {
            return;
        }
        let info = get_version_info(path).expect("version info");
        assert_eq!(
            info.product_version.as_deref(),
            Some("1.2401.240125003-2401")
        );
        assert!(info.file_version.is_some());
    }

    #[test]
    fn rejects_block_without_file_version_string() {
        // EasyAntiCheat_EOS.exe has ProductVersion/CompanyName strings but no
        // FileVersion string; .NET 8 discards the whole block.
        let path = "C:\\Program Files (x86)\\EasyAntiCheat_EOS\\EasyAntiCheat_EOS.exe";
        if !std::path::Path::new(path).exists() {
            return;
        }
        let info = get_version_info(path).expect("version info");
        assert_eq!(info, FileVersionInfo::default());
    }
}
