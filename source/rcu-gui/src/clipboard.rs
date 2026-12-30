//! Win32 clipboard access (replaces `System.Windows.Forms.Clipboard`).
//!
//! Uses `CF_UNICODETEXT` with `GlobalAlloc(GMEM_MOVEABLE)` so pasted text is
//! UTF-16 and interoperates with every Windows application.

use std::ptr;

use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};

const CF_UNICODETEXT: u32 = 13;

/// `Clipboard.SetText(text)`.
pub fn set_text(text: &str) -> Result<(), String> {
    let wide: Vec<u16> = text
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let bytes = wide.len() * std::mem::size_of::<u16>();

    unsafe {
        OpenClipboard(None).map_err(|e| e.message())?;
        let result = (|| -> Result<(), String> {
            EmptyClipboard().map_err(|e| e.message())?;
            let hglobal = GlobalAlloc(GMEM_MOVEABLE, bytes).map_err(|e| e.message())?;
            let locked = GlobalLock(hglobal);
            if locked.is_null() {
                let _ = GlobalFree(Some(hglobal));
                return Err("GlobalLock failed".to_string());
            }
            ptr::copy_nonoverlapping(wide.as_ptr() as *const u8, locked as *mut u8, bytes);
            let _ = GlobalUnlock(hglobal);
            // Ownership of the global memory passes to the clipboard on success.
            let handle = HANDLE(hglobal.0);
            if let Err(e) = SetClipboardData(CF_UNICODETEXT, Some(handle)) {
                let _ = GlobalFree(Some(hglobal));
                return Err(e.message());
            }
            Ok(())
        })();
        let _ = CloseClipboard();
        result
    }
}

/// `Clipboard.GetText()`; returns `None` when the clipboard has no text.
pub fn get_text() -> Option<String> {
    unsafe {
        OpenClipboard(None).ok()?;
        let result = (|| -> Option<String> {
            let handle = GetClipboardData(CF_UNICODETEXT).ok()?;
            let hglobal = HGLOBAL(handle.0);
            let locked = GlobalLock(hglobal);
            if locked.is_null() {
                return None;
            }
            let mut len = 0usize;
            let ptr = locked as *const u16;
            while *ptr.add(len) != 0 {
                len += 1;
            }
            let slice = std::slice::from_raw_parts(ptr, len);
            let text = String::from_utf16_lossy(slice);
            let _ = GlobalUnlock(hglobal);
            Some(text)
        })();
        let _ = CloseClipboard();
        result
    }
}
