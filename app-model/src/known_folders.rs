//! Port of `Klocman.Native.KnownFolders` (`SHGetKnownFolderPath` wrapper).

/// Known folder id for the user's Downloads directory.
/// `{374DE290-123F-4565-9164-39C4925E467B}`
pub const FOLDERID_DOWNLOADS_BYTES: (u32, u16, u16, [u8; 8]) =
    (0x374DE290, 0x123F, 0x4565, [0x91, 0x64, 0x39, 0xC4, 0x92, 0x5E, 0x46, 0x7B]);

/// `KnownFolders.GetKnownFolderPath(Guid)`.
///
/// Returns `None` when the shell call fails (matches `string.IsNullOrWhiteSpace`
/// handling in callers: the original helper returns null on failure).
#[cfg(windows)]
pub fn get_known_folder_path(guid: (u32, u16, u16, [u8; 8])) -> Option<String> {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{SHGetKnownFolderPath, KF_FLAG_DEFAULT};
    use windows::core::GUID;

    let rfid = GUID {
        data1: guid.0,
        data2: guid.1,
        data3: guid.2,
        data4: guid.3,
    };
    // SAFETY: rfid points to a valid GUID on the stack; the returned PWSTR is
    // owned by the shell allocator and released with CoTaskMemFree below.
    let pwstr = unsafe { SHGetKnownFolderPath(&rfid, KF_FLAG_DEFAULT, None) }.ok()?;
    // SAFETY: pwstr is a NUL-terminated UTF-16 string allocated by the shell.
    let result = unsafe { pwstr.to_string() }.ok();
    // SAFETY: pwstr came from SHGetKnownFolderPath's CoTaskMem allocation.
    unsafe { CoTaskMemFree(Some(pwstr.0 as *const core::ffi::c_void)) };
    result.filter(|s| !s.trim().is_empty())
}

#[cfg(not(windows))]
pub fn get_known_folder_path(_guid: (u32, u16, u16, [u8; 8])) -> Option<String> {
    None
}

/// `KnownFolders.GetDownloadsPath()` shorthand used by the config.
pub fn get_downloads_path() -> Option<String> {
    get_known_folder_path(FOLDERID_DOWNLOADS_BYTES)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn downloads_resolves_on_windows() {
        #[cfg(windows)]
        {
            let p = get_downloads_path();
            assert!(p.is_some(), "Downloads known folder should resolve");
            assert!(!p.unwrap().is_empty());
        }
        #[cfg(not(windows))]
        assert!(get_downloads_path().is_none());
    }
}
