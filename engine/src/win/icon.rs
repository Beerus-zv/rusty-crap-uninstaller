//! `DrawingTools.ExtractAssociatedIcon` equivalent built on
//! `SHGetFileInfoW` + `GetIconInfo` + `GetDIBits`.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use app_model::icon::IconBitmap;

fn icon_cache() -> &'static Mutex<HashMap<String, Option<IconBitmap>>> {
    static CACHE: OnceLock<Mutex<HashMap<String, Option<IconBitmap>>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Drops cached icon extractions; called at the start of every scan so a
/// changed executable on disk is picked up by the next scan.
pub fn clear_icon_cache() {
    if let Ok(mut guard) = icon_cache().lock() {
        guard.clear();
    }
}

/// `UninstallToolsGlobalConfig.TryExtractAssociatedIcon`: returns `None` when
/// the path is missing or the shell has no icon for it.
pub fn try_extract_associated_icon(path: Option<&str>) -> Option<IconBitmap> {
    let path = path?;
    if path.is_empty() || !std::path::Path::new(path).is_file() {
        return None;
    }
    let key = path.to_lowercase();
    if let Ok(guard) = icon_cache().lock() {
        if let Some(cached) = guard.get(&key) {
            return cached.clone();
        }
    }
    let result = extract_associated_icon_windows(path);
    if let Ok(mut guard) = icon_cache().lock() {
        guard.insert(key, result.clone());
    }
    result
}

/// `SystemIcons.Shield` equivalent via `SHGetStockIconInfo(SIID_SHIELD)`.
/// Used by `ScriptFactory` for templated entries without an icon.
pub fn try_extract_stock_shield_icon() -> Option<IconBitmap> {
    #[cfg(windows)]
    {
        use windows::Win32::UI::Shell::{
            SHGetStockIconInfo, SHGSI_ICON, SHGSI_LARGEICON, SHSTOCKICONINFO, SIID_SHIELD,
        };
        let mut info = SHSTOCKICONINFO {
            cbSize: std::mem::size_of::<SHSTOCKICONINFO>() as u32,
            ..Default::default()
        };
        // SAFETY: `info` is a valid writable struct with cbSize set.
        let hr = unsafe { SHGetStockIconInfo(SIID_SHIELD, SHGSI_ICON | SHGSI_LARGEICON, &mut info) };
        if hr.is_err() || info.hIcon.0.is_null() {
            return None;
        }
        let result = icon_handle_to_bitmap(info.hIcon);
        // SAFETY: handle is owned by us after SHGetStockIconInfo.
        let _ = unsafe { windows::Win32::UI::WindowsAndMessaging::DestroyIcon(info.hIcon) };
        result
    }
    #[cfg(not(windows))]
    {
        None
    }
}

#[cfg(windows)]
fn extract_associated_icon_windows(path: &str) -> Option<IconBitmap> {
    use std::mem::size_of;

    use windows::Win32::UI::Shell::{SHGetFileInfoW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON};
    use windows::Win32::UI::WindowsAndMessaging::DestroyIcon;

    let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    let mut info = SHFILEINFOW::default();
    // SAFETY: `wide` is NUL terminated and `info` is a valid writable struct.
    let ok = unsafe {
        SHGetFileInfoW(
            windows::core::PCWSTR(wide.as_ptr()),
            Default::default(),
            Some(&mut info),
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        )
    };
    if ok == 0 || info.hIcon.0.is_null() {
        return None;
    }

    let result = icon_handle_to_bitmap(info.hIcon);
    // SAFETY: handle came from SHGetFileInfoW and is ours to destroy.
    let _ = unsafe { DestroyIcon(info.hIcon) };
    result
}

#[cfg(windows)]
fn icon_handle_to_bitmap(
        hicon: windows::Win32::UI::WindowsAndMessaging::HICON,
    ) -> Option<IconBitmap> {
        use std::ffi::c_void;
        use std::mem::size_of;

        use windows::Win32::Graphics::Gdi::{
            BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, DeleteDC,
            DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC, DIB_RGB_COLORS, HGDIOBJ,
        };
        use windows::Win32::UI::WindowsAndMessaging::{GetIconInfo, ICONINFO};

        let mut icon_info = ICONINFO::default();
        // SAFETY: valid HICON and out struct.
        if unsafe { GetIconInfo(hicon, &mut icon_info) }.is_err() {
            return None;
        }
        let color = icon_info.hbmColor;
        let mask = icon_info.hbmMask;
        let cleanup = |color: windows::Win32::Graphics::Gdi::HBITMAP,
                       mask: windows::Win32::Graphics::Gdi::HBITMAP| {
            // SAFETY: both bitmaps are owned by us after GetIconInfo.
            unsafe {
                if !color.0.is_null() {
                    let _ = DeleteObject(HGDIOBJ(color.0));
                }
                if !mask.0.is_null() {
                    let _ = DeleteObject(HGDIOBJ(mask.0));
                }
            }
        };
        if color.0.is_null() {
            cleanup(color, mask);
            return None;
        }

        let mut bmp = BITMAP::default();
        // SAFETY: `bmp` is a valid BITMAP out buffer.
        let got = unsafe {
            GetObjectW(
                HGDIOBJ(color.0),
                size_of::<BITMAP>() as i32,
                Some(&mut bmp as *mut _ as *mut c_void),
            )
        };
        if got == 0 || bmp.bmWidth <= 0 || bmp.bmHeight <= 0 {
            cleanup(color, mask);
            return None;
        }
        let width = bmp.bmWidth;
        let height = bmp.bmHeight;
        let mut pixels = vec![0u8; (width * height * 4) as usize];

        let mut bmi = BITMAPINFO::default();
        bmi.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        };

        // SAFETY: DC is created/destroyed in scope; `pixels` is large enough for
        // width*height 32bpp scan lines requested in `bmi`.
        let lines = unsafe {
            let screen_dc = GetDC(None);
            let mem_dc = CreateCompatibleDC(Some(screen_dc));
            let lines = GetDIBits(
                mem_dc,
                color,
                0,
                height as u32,
                Some(pixels.as_mut_ptr() as *mut c_void),
                &mut bmi,
                DIB_RGB_COLORS,
            );
            let _ = DeleteDC(mem_dc);
            ReleaseDC(None, screen_dc);
            lines
        };
        cleanup(color, mask);
        if lines == 0 {
            return None;
        }

        // GetDIBits at 32bpp BI_RGB yields BGRA bytes. Icons whose colour
        // bitmap carries no alpha channel use the monochrome mask instead.
        let has_alpha = pixels.chunks_exact(4).any(|px| px[3] != 0);
        if !has_alpha {
            fill_alpha_from_mask(&mut pixels, width, height, mask);
        }

        Some(IconBitmap {
            width,
            height,
            bgra: pixels,
        })
}

#[cfg(windows)]
fn fill_alpha_from_mask(
        pixels: &mut [u8],
        width: i32,
        height: i32,
        mask: windows::Win32::Graphics::Gdi::HBITMAP,
    ) {
        use std::ffi::c_void;
        use std::mem::size_of;

        use windows::Win32::Graphics::Gdi::{
            BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, DeleteDC, GetDC, GetDIBits,
            ReleaseDC, DIB_RGB_COLORS,
        };
        if mask.0.is_null() {
            for px in pixels.chunks_exact_mut(4) {
                px[3] = 0xFF;
            }
            return;
        }
        let mut mask_bits = vec![0u8; (width * height * 4) as usize];
        let mut bmi = BITMAPINFO::default();
        bmi.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        };
        // SAFETY: same buffer sizing rules as the colour bitmap conversion.
        let lines = unsafe {
            let screen_dc = GetDC(None);
            let mem_dc = CreateCompatibleDC(Some(screen_dc));
            let lines = GetDIBits(
                mem_dc,
                mask,
                0,
                height as u32,
                Some(mask_bits.as_mut_ptr() as *mut c_void),
                &mut bmi,
                DIB_RGB_COLORS,
            );
            let _ = DeleteDC(mem_dc);
            ReleaseDC(None, screen_dc);
            lines
        };
        if lines == 0 {
            for px in pixels.chunks_exact_mut(4) {
                px[3] = 0xFF;
            }
            return;
        }
        for (px, m) in pixels.chunks_exact_mut(4).zip(mask_bits.chunks_exact(4)) {
            // Mask byte 0 means "set" (opaque) on the AND mask.
            px[3] = if m[0] == 0 { 0xFF } else { 0x00 };
        }
    }

#[cfg(not(windows))]
fn extract_associated_icon_windows(_path: &str) -> Option<IconBitmap> {
    None
}
