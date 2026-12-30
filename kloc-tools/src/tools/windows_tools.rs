//! Port of `Klocman.Tools.WindowsTools` (C# `Tools/WindowsTools.cs`).

use std::sync::atomic::{AtomicI64, Ordering};

use crate::native::Csidl;

/// .NET `Version`: missing Build/Revision are `-1`.
pub type Version = (i32, i32, i32, i32);

pub const WINDOWS10: Version = (10, 0, -1, -1);
pub const WINDOWS8P1: Version = (6, 3, -1, -1);
pub const WINDOWS_SERVER2012R2: Version = (6, 3, -1, -1);
pub const WINDOWS8: Version = (6, 2, -1, -1);
pub const WINDOWS_SERVER2012: Version = (6, 2, -1, -1);
pub const WINDOWS7: Version = (6, 1, -1, -1);
pub const WINDOWS_SERVER2008R2: Version = (6, 1, -1, -1);
pub const WINDOWS_SERVER2008: Version = (6, 0, -1, -1);
pub const WINDOWS_VISTA: Version = (6, 0, -1, -1);
pub const WINDOWS_SERVER2003R2: Version = (5, 2, -1, -1);
pub const WINDOWS_SERVER2003: Version = (5, 2, -1, -1);
pub const WINDOWS_XP64: Version = (5, 2, -1, -1);
pub const WINDOWS_XP: Version = (5, 1, -1, -1);
pub const WINDOWS2000: Version = (5, 0, -1, -1);

/// Parse a .NET `Version` string (2 to 4 non-negative `i32` components).
pub fn parse_version(s: &str) -> Option<Version> {
    let parts: Vec<&str> = s.trim().split('.').collect();
    if parts.len() < 2 || parts.len() > 4 {
        return None;
    }
    let mut vals = [-1i32; 4];
    for (i, p) in parts.iter().enumerate() {
        if p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let v: i32 = p.parse().ok()?;
        if v < 0 {
            return None;
        }
        vals[i] = v;
    }
    Some((vals[0], vals[1], vals[2], vals[3]))
}

fn registry_key_string(hkey: winreg::HKEY, path: &str, value_name: &str) -> Option<String> {
    let root = winreg::RegKey::predef(hkey);
    let key = root.open_subkey(path).ok()?;
    key.get_value::<String, _>(value_name).ok()
}

/// `WindowsTools.CheckNetFramework4Installed`.
/// Reads `HKLM\SOFTWARE\Microsoft\NET Framework Setup\NDP\v4\{Full|Client}`,
/// checks `Install == "1"`, then `Version` (empty/missing -> 4.0.0).
pub fn check_net_framework4_installed(full: bool) -> Option<Version> {
    use winreg::enums::HKEY_LOCAL_MACHINE;
    let ndp = "SOFTWARE\\Microsoft\\NET Framework Setup\\NDP";
    let root = winreg::RegKey::predef(HKEY_LOCAL_MACHINE);
    let ndp_key = root.open_subkey(ndp).ok()?;
    let keys: Vec<String> = ndp_key.enum_keys().filter_map(|r| r.ok()).collect();
    if !keys.iter().any(|k| k == "v4") {
        return None;
    }
    let net_key = ndp_key.open_subkey("v4").ok()?;
    let sub_keys: Vec<String> = net_key.enum_keys().filter_map(|r| r.ok()).collect();
    let sub_key_name = if full { "Full" } else { "Client" };
    if !sub_keys.iter().any(|k| k == sub_key_name) {
        return None;
    }
    let sub_key = net_key.open_subkey(sub_key_name).ok()?;
    let install: String = sub_key.get_value("Install").unwrap_or_default();
    if install != "1" {
        return None;
    }
    let version = sub_key
        .get_value::<String, _>("Version")
        .ok()
        .and_then(|s| crate::extensions::registry_key_ext::get_string_safe_from_str(Some(&s)))
        .unwrap_or_default();
    if version.is_empty() {
        Some((4, 0, 0, -1))
    } else {
        parse_version(&version)
    }
}

/// `WindowsTools.CheckNetFramework35Installed`.
/// The C# probes by loading `System.Core, Version=3.5.0.0`; the registry key
/// `NDP\v3.5\Install == 1` is the same condition on disk and is what the port
/// checks.
pub fn check_net_framework35_installed() -> bool {
    use winreg::enums::HKEY_LOCAL_MACHINE;
    match registry_key_string(
        HKEY_LOCAL_MACHINE,
        "SOFTWARE\\Microsoft\\NET Framework Setup\\NDP\\v3.5",
        "Install",
    ) {
        Some(v) => v.trim() == "1",
        None => false,
    }
}

/// `WindowsTools.GetEnvironmentPath` — `SHGetSpecialFolderPath(0, buf, target, false)`.
/// User default locale name (`GetUserDefaultLocaleName`), e.g. `es-CO`.
pub fn get_user_locale_name() -> Option<String> {
    #[cfg(windows)]
    {
        use windows::Win32::Globalization::GetUserDefaultLocaleName;
        let mut buf = [0u16; 85];
        // SAFETY: buf is a valid LOCALE_NAME_MAX_LENGTH buffer.
        let len = unsafe { GetUserDefaultLocaleName(&mut buf) };
        if len <= 0 {
            return None;
        }
        let len = (len as usize - 1).min(buf.len());
        Some(String::from_utf16_lossy(&buf[..len]))
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// `GetLocaleInfoEx(user default locale, lctype)` as a string.
pub fn get_locale_info_string(lctype: u32) -> Option<String> {
    #[cfg(windows)]
    {
        use windows::core::PCWSTR;
        use windows::Win32::Globalization::GetLocaleInfoEx;
        let locale = get_user_locale_name()?;
        let wide: Vec<u16> = locale.encode_utf16().chain(std::iter::once(0)).collect();
        // SAFETY: wide is NUL-terminated; the first call asks for the required length.
        let needed = unsafe { GetLocaleInfoEx(PCWSTR(wide.as_ptr()), lctype, None) };
        if needed <= 0 {
            return None;
        }
        let mut buf = vec![0u16; needed as usize];
        // SAFETY: buf holds `needed` UTF-16 units as reported above.
        let written = unsafe { GetLocaleInfoEx(PCWSTR(wide.as_ptr()), lctype, Some(&mut buf)) };
        if written <= 0 {
            return None;
        }
        let len = (written as usize - 1).min(buf.len());
        Some(String::from_utf16_lossy(&buf[..len]))
    }
    #[cfg(not(windows))]
    {
        let _ = lctype;
        None
    }
}

/// `LOCALE_SSHORTDATE` of the current user locale; `M/d/yyyy` fallback.
pub fn get_short_date_pattern() -> String {
    get_locale_info_string(31).unwrap_or_else(|| "M/d/yyyy".to_string())
}

/// `LOCALE_SDECIMAL` of the current user locale; `.` fallback.
pub fn get_decimal_separator() -> String {
    get_locale_info_string(14).unwrap_or_else(|| ".".to_string())
}

/// `LOCALE_SDATE` of the current user locale; `/` fallback.
pub fn get_date_separator() -> String {
    get_locale_info_string(29).unwrap_or_else(|| "/".to_string())
}

pub fn get_environment_path(target: Csidl) -> String {
    #[cfg(windows)]
    {
        use windows::Win32::UI::Shell::SHGetSpecialFolderPathW;
        let mut buf = [0u16; 260];
        // SAFETY: buf is a valid 260-wide buffer, NUL-filled; fCreate = false.
        let ok = unsafe { SHGetSpecialFolderPathW(None, &mut buf, target as i32, false) };
        if ok.as_bool() {
            let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            String::from_utf16_lossy(&buf[..len])
        } else {
            String::new()
        }
    }
    #[cfg(not(windows))]
    {
        let _ = target;
        String::new()
    }
}

/// `WindowsTools.GetProgramFilesX86Path`.
pub fn get_program_files_x86_path() -> String {
    match std::env::var("ProgramFiles(x86)") {
        Ok(v) if !v.is_empty() => v,
        _ => get_environment_path(Csidl::ProgramFiles),
    }
}

/// `WindowsTools.GetSystemDrive`: `Path.GetPathRoot(CSIDL_WINDOWS)`, e.g. `C:\`.
pub fn get_system_drive() -> String {
    let win = get_environment_path(Csidl::Windows);
    match win.find(':') {
        Some(i) => format!("{}:\\", &win[..i]),
        None => String::new(),
    }
}

/// `WindowsTools.GetSystemDriveName`: e.g. `C:`.
pub fn get_system_drive_name() -> String {
    let root = get_system_drive();
    root.trim_end_matches(['\\', '/']).to_string()
}

static UNIQUE_USER_ID: AtomicI64 = AtomicI64::new(0);

/// Current user's SID string, e.g. `S-1-5-21-...`.
pub fn get_user_sid_string() -> Option<String> {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::{CloseHandle, HANDLE, HLOCAL, LocalFree};
        use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
        use windows::Win32::Security::{
            GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser,
        };
        use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
        // SAFETY: token handle closed on every path; buffers sized from the
        // first GetTokenInformation call's ReturnLength.
        unsafe {
            let mut token = HANDLE::default();
            OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).ok()?;
            let mut len: u32 = 0;
            let _ = GetTokenInformation(token, TokenUser, None, 0, &mut len);
            if len == 0 {
                let _ = CloseHandle(token);
                return None;
            }
            let mut buf = vec![0u8; len as usize];
            if GetTokenInformation(
                token,
                TokenUser,
                Some(buf.as_mut_ptr() as *mut core::ffi::c_void),
                len,
                &mut len,
            )
            .is_err()
            {
                let _ = CloseHandle(token);
                return None;
            }
            let token_user = &*(buf.as_ptr() as *const TOKEN_USER);
            let sid = token_user.User.Sid;
            let mut sid_str = windows::core::PWSTR::null();
            let res = ConvertSidToStringSidW(sid, &mut sid_str);
            let _ = CloseHandle(token);
            res.ok()?;
            let s = sid_str.to_string().ok();
            let _ = LocalFree(Some(HLOCAL(sid_str.0 as *mut core::ffi::c_void)));
            s
        }
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// `WindowsTools.GetUserSid().Value`.
pub fn get_user_sid_value() -> String {
    get_user_sid_string().unwrap_or_default()
}

/// `WindowsTools.GetUniqueUserId`: replace every non-digit with a space,
/// split on whitespace, sum `long.Parse` of the parts (wrapping on overflow).
pub fn get_unique_user_id() -> i64 {
    let cached = UNIQUE_USER_ID.load(Ordering::SeqCst);
    if cached != 0 {
        return cached;
    }
    let sid = get_user_sid_value();
    let mut sum: i64 = 0;
    for part in sid.split(|c: char| !c.is_ascii_digit()) {
        if part.is_empty() {
            continue;
        }
        let v: i64 = part.parse().unwrap_or(0);
        sum = sum.wrapping_add(v);
    }
    UNIQUE_USER_ID.store(sum, Ordering::SeqCst);
    sum
}

const LIBRARY_TYPES: &[&str] = &["DLL", "SYS"];

const SYSTEM_EXECUTABLE_TYPES: &[&str] = &[
    "BAT", "BIN", "CMD", "COM", "CPL", "EXE", "GADGET", "INF1", "INS", "INX", "ISU", "JOB",
    "JSE", "LNK", "MSC", "MSI", "MSP", "MST", "PAF", "PIF", "PS1", "REG", "RGS", "SCT", "SHB",
    "SHS", "U3P", "VB", "VBE", "VBS", "VBSCRIPT", "WS", "WSF",
];

const THIRD_PARTY_EXECUTABLE_TYPES: &[&str] = &[
    "0XE", "73K", "89K", "A6P", "AC", "ACC", "ACR", "ACTM", "AHK", "AIR", "APP", "ARSCRIPT",
    "AS", "ASB", "AWK", "AZW2", "BEAM", "BTM", "CEL", "CELX", "CHM", "COF", "CRT", "DEK", "DLD",
    "DMC", "DOCM", "DOTM", "DXL", "EAR", "EBM", "EBS", "EBS2", "ECF", "EHAM", "ELF", "ES", "EX4",
    "EXOPC", "EZS", "FAS", "FKY", "FPI", "FRS", "FXP", "GS", "HAM", "HMS", "HPF", "HTA", "IIM",
    "IPF", "ISP", "JAR", "JS", "JSX", "KIX", "LO", "LS", "MAM", "MCR", "MEL", "MPX", "MRC", "MS",
    "MS", "MXE", "NEXE", "OBS", "ORE", "OTM", "PEX", "PLX", "POTM", "PPAM", "PPSM", "PPTM",
    "PRC", "PVD", "PWC", "PYC", "PYO", "QPX", "RBX", "ROX", "RPJ", "S2A", "SBS", "SCA", "SCAR",
    "SCB", "SCR", "SCRIPT", "SMM", "SPR", "TCP", "THM", "TLB", "TMS", "UDF", "UPX", "URL", "VLX",
    "VPM", "WCM", "WIDGET", "WIZ", "WPK", "WPM", "XAP", "XBAP", "XLAM", "XLM", "XLSM", "XLTM",
    "XQT", "XYS", "ZL9",
];

fn ends_with_ignore_case(s: &str, suffix: &str) -> bool {
    // CurrentCultureIgnoreCase on ASCII suffixes: compare the char tail.
    let sc = s.chars().count();
    let nc = suffix.chars().count();
    if nc > sc {
        return false;
    }
    s.chars()
        .skip(sc - nc)
        .zip(suffix.chars())
        .all(|(a, b)| a.to_lowercase().eq(b.to_lowercase()))
}

/// `WindowsTools.IsExectuable(filename, onlySystemTypes, includeLibraries)`.
/// Only the string is compared; the file does not have to exist.
/// Trailing `'` and `"` are trimmed case-insensitively (the C#
/// `ExtendedTrimEndAny(new[]{"'", "\""}, CurrentCultureIgnoreCase)`).
pub fn is_executable(filename: &str, only_system_types: bool, include_libraries: bool) -> bool {
    let filename = filename.trim_end_matches(['\'', '"']);
    if include_libraries && LIBRARY_TYPES.iter().any(|x| ends_with_ignore_case(filename, x)) {
        return true;
    }
    if SYSTEM_EXECUTABLE_TYPES
        .iter()
        .any(|x| ends_with_ignore_case(filename, x))
    {
        return true;
    }
    if !only_system_types
        && THIRD_PARTY_EXECUTABLE_TYPES
            .iter()
            .any(|x| ends_with_ignore_case(filename, x))
    {
        return true;
    }
    false
}

/// Original C# spelling kept as the primary export.
pub fn is_exectuable(filename: &str, only_system_types: bool) -> bool {
    is_executable(filename, only_system_types, false)
}

/// `WindowsTools.IsExectuable` 3-argument overload.
pub fn is_exectuable_with_libraries(
    filename: &str,
    only_system_types: bool,
    include_libraries: bool,
) -> bool {
    is_executable(filename, only_system_types, include_libraries)
}

/// `WindowsTools.IsNetworkAvailable(minimumSpeed)`.
/// Up = 1 (`IfOperStatusUp`); loopback type 24; tunnel type 131.
pub fn is_network_available(minimum_speed_bps: i64) -> bool {
    #[cfg(windows)]
    {
        use windows::Win32::NetworkManagement::IpHelper::{
            FreeMibTable, GetIfTable2, IF_TYPE_SOFTWARE_LOOPBACK, IF_TYPE_TUNNEL, MIB_IF_TABLE2,
        };
        const IF_OPER_STATUS_UP: i32 = 1;
        // SAFETY: table pointer freed via FreeMibTable on every path; entries
        // indexed 0..NumEntries.
        unsafe {
            let mut table: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
            if GetIfTable2(&mut table).0 != 0 || table.is_null() {
                return false;
            }
            let num = (*table).NumEntries as usize;
            let rows = (*table).Table.as_ptr();
            let mut result = false;
            for i in 0..num {
                let row = &*rows.add(i);
                if row.OperStatus.0 != IF_OPER_STATUS_UP {
                    continue;
                }
                if row.Type == IF_TYPE_SOFTWARE_LOOPBACK || row.Type == IF_TYPE_TUNNEL {
                    continue;
                }
                let speed = row.ReceiveLinkSpeed.min(row.TransmitLinkSpeed) as i64;
                let _ = speed;
                if (row.ReceiveLinkSpeed as i64) < minimum_speed_bps
                    && (row.TransmitLinkSpeed as i64) < minimum_speed_bps
                {
                    continue;
                }
                let desc = wide_array_to_string(&row.Description);
                let alias = wide_array_to_string(&row.Alias);
                if desc.to_lowercase().contains("virtual") || alias.to_lowercase().contains("virtual")
                {
                    continue;
                }
                if desc.eq_ignore_ascii_case("Microsoft Loopback Adapter") {
                    continue;
                }
                result = true;
                break;
            }
            FreeMibTable(table as *const core::ffi::c_void);
            result
        }
    }
    #[cfg(not(windows))]
    {
        let _ = minimum_speed_bps;
        false
    }
}

#[cfg(windows)]
fn wide_array_to_string(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
}

/// `WindowsTools.IsNetworkAvailable()`.
pub fn is_network_available_default() -> bool {
    is_network_available(0)
}

/// `WindowsTools.GetInstalledWebBrowsers`.
pub fn get_installed_web_browsers() -> Vec<String> {
    use winreg::enums::HKEY_LOCAL_MACHINE;
    let mut results: Vec<String> = Vec::new();
    let candidates = [
        format!(
            "{}\\Internet Explorer\\iexplore.exe",
            get_program_files_x86_path()
        ),
        format!(
            "{}\\Internet Explorer\\iexplore.exe",
            get_environment_path(Csidl::ProgramFiles)
        ),
        format!(
            "{}\\SystemApps\\Microsoft.MicrosoftEdge_8wekyb3d8bbwe\\MicrosoftEdgeCP.exe",
            get_environment_path(Csidl::Windows)
        ),
        format!(
            "{}\\SystemApps\\Microsoft.MicrosoftEdge_8wekyb3d8bbwe\\MicrosoftEdge.exe",
            get_environment_path(Csidl::Windows)
        ),
    ];
    for c in candidates {
        if std::path::Path::new(&c).exists() {
            results.push(c);
        }
    }

    let root = winreg::RegKey::predef(HKEY_LOCAL_MACHINE);
    for key_name in [
        "SOFTWARE\\Clients\\StartMenuInternet",
        "SOFTWARE\\WOW6432Node\\Clients\\StartMenuInternet",
    ] {
        let Ok(key) = root.open_subkey(key_name) else {
            continue;
        };
        let subkeys: Vec<String> = key.enum_keys().filter_map(|r| r.ok()).collect();
        for registry_key in subkeys {
            let subkey = format!("{registry_key}\\shell\\open\\command");
            if let Ok(command_key) = key.open_subkey(&subkey) {
                if let Ok(path) = command_key.get_value::<String, _>("") {
                    results.push(path.trim_matches('"').to_string());
                }
            }
        }
    }
    results.dedup_by(|a, b| a.to_lowercase() == b.to_lowercase());
    results
}

/// `WindowsTools.OpenControlPanelApplet`. Starts `control.exe /name Microsoft.<name>`.
pub fn open_control_panel_applet(
    target: crate::native::ControlPanelCanonicalNames,
) -> std::io::Result<()> {
    let system_dir = get_environment_path(Csidl::System);
    let cpl = std::path::Path::new(&system_dir).join("control.exe");
    let cpl = if cpl.exists() {
        cpl
    } else {
        std::path::PathBuf::from("control.exe")
    };
    std::process::Command::new(cpl)
        .args(["/name", &format!("Microsoft.{}", target.name())])
        .spawn()
        .map(|_| ())
}

/// `WindowsTools.OpenExplorerFocusedOnObject`.
pub fn open_explorer_focused_on_object(object_path: &str) -> std::io::Result<()> {
    std::process::Command::new("explorer.exe")
        .arg(format!("/select,\"{object_path}\""))
        .spawn()
        .map(|_| ())
}

/// `WindowsTools.ResolveShortcut`: COM `ShellLink` + `IPersistFile::Load` +
/// `IShellLinkW::GetPath` into a 260-char buffer.
pub fn resolve_shortcut(filename: &str) -> Result<String, String> {
    #[cfg(windows)]
    {
        use std::ffi::c_void;
        use windows::Win32::System::Com::{
            CoCreateInstance, CoInitializeEx, IPersistFile, CLSCTX_INPROC_SERVER,
            COINIT_APARTMENTTHREADED, STGM_READ,
        };
        use windows::core::{GUID, Interface, PCWSTR};
        // CLSID_ShellLink {00021401-0000-0000-C000-000000000046}
        let clsid_shell_link = GUID::from_u128(0x0002_1401_0000_0000_c000_0000_0000_0046);
        // SAFETY: CoInitializeEx is idempotent per thread (S_FALSE tolerated);
        // the COM object and vtable call are valid while `persist` is alive.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let persist: IPersistFile =
                CoCreateInstance(&clsid_shell_link, None, CLSCTX_INPROC_SERVER)
                    .map_err(|e| e.message())?;
            let wide: Vec<u16> = filename
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();
            persist
                .Load(PCWSTR(wide.as_ptr()), STGM_READ)
                .map_err(|e| e.message())?;

            let raw = Interface::as_raw(&persist);
            let vtable = *(raw as *const *const usize);
            // IShellLinkW: IUnknown(0-2), then GetPath(3)
            let get_path: unsafe extern "system" fn(
                *mut c_void,
                *mut u16,
                i32,
                *mut c_void,
                u32,
            ) -> i32 = std::mem::transmute(*vtable.add(3));

            let mut sb = [0u16; 260];
            let mut find_data = [0u8; 592];
            let hr = get_path(
                raw,
                sb.as_mut_ptr(),
                sb.len() as i32,
                find_data.as_mut_ptr() as *mut c_void,
                0,
            );
            if hr < 0 {
                return Err(format!("IShellLinkW::GetPath failed: 0x{hr:08X}"));
            }
            let len = sb.iter().position(|&c| c == 0).unwrap_or(sb.len());
            Ok(String::from_utf16_lossy(&sb[..len]))
        }
    }
    #[cfg(not(windows))]
    {
        let _ = filename;
        Err("resolve_shortcut requires Windows".to_string())
    }
}

/// `WindowsTools.FlashWindowEx(Form)`. `focused` is `form.Focused`.
pub fn flash_window_ex(hwnd: isize, focused: bool) -> bool {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::{
            FlashWindowEx, FLASHWINFO, FLASHWINFO_FLAGS, FLASHW_ALL, FLASHW_TIMER,
            FLASHW_TIMERNOFG,
        };
        let mut info = FLASHWINFO {
            cbSize: std::mem::size_of::<FLASHWINFO>() as u32,
            hwnd: HWND(hwnd as *mut core::ffi::c_void),
            dwFlags: FLASHWINFO_FLAGS(0),
            uCount: 0,
            dwTimeout: 0,
        };
        if focused {
            info.dwFlags = FLASHWINFO_FLAGS(FLASHW_ALL.0 | FLASHW_TIMER.0);
            info.uCount = 3;
        } else {
            info.dwFlags = FLASHWINFO_FLAGS(FLASHW_ALL.0 | FLASHW_TIMERNOFG.0);
            info.uCount = u32::MAX;
        }
        // SAFETY: info is a fully initialized FLASHWINFO with cbSize set.
        unsafe { FlashWindowEx(&info).as_bool() }
    }
    #[cfg(not(windows))]
    {
        let _ = (hwnd, focused);
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_parse() {
        assert_eq!(parse_version("4.8.03761"), Some((4, 8, 3761, -1)));
        assert_eq!(parse_version("10.0"), Some((10, 0, -1, -1)));
        assert_eq!(parse_version("1.2.3.4"), Some((1, 2, 3, 4)));
        assert_eq!(parse_version("1"), None);
        assert_eq!(parse_version("1.2.3.4.5"), None);
        assert_eq!(parse_version("a.b"), None);
        assert_eq!(parse_version(""), None);
        assert_eq!(parse_version("1.-2"), None);
    }

    #[test]
    fn executable_type_checks() {
        assert!(is_executable("setup.exe", true, false));
        assert!(is_executable("setup.EXE", true, false));
        assert!(is_executable("file.bat", true, false));
        assert!(!is_executable("file.js", true, false));
        assert!(is_executable("file.js", false, false));
        assert!(!is_executable("file.dll", false, false));
        assert!(is_executable("file.dll", false, true));
        assert!(is_executable("file.sys", false, true));
        // trailing quotes trimmed
        assert!(is_executable("setup.exe\"", true, false));
        assert!(is_executable("setup.exe'", true, false));
        // Suffix match without dot is how the original behaves
        assert!(is_executable("notreallyanexe", true, false));
        assert!(is_exectuable("x.msi", true));
        assert!(is_exectuable_with_libraries("x.SYS", true, true));
        assert!(!is_exectuable_with_libraries("x.SYS", true, false));
    }

    #[test]
    fn environment_paths_are_absolute() {
        let win = get_environment_path(Csidl::Windows);
        assert!(!win.is_empty(), "CSIDL_WINDOWS must resolve");
        assert!(win.to_lowercase().contains("windows"));
        let drive = get_system_drive();
        assert!(drive.ends_with(":\\"));
        let name = get_system_drive_name();
        let expected = drive.trim_end_matches(['\\', '/']).to_string();
        assert_eq!(name, expected);
        assert!(name.ends_with(':'));
    }

    #[test]
    fn program_files_x86_nonempty() {
        assert!(!get_program_files_x86_path().is_empty());
    }

    #[test]
    fn user_sid_and_unique_id() {
        let sid = get_user_sid_value();
        assert!(sid.starts_with("S-1-"), "sid was {sid:?}");
        let id = get_unique_user_id();
        assert_ne!(id, 0);
        assert_eq!(id, get_unique_user_id());
    }

    #[test]
    fn network_available_does_not_panic() {
        let _ = is_network_available(0);
        let _ = is_network_available_default();
        let _ = is_network_available(i64::MAX);
    }

    #[test]
    fn web_browsers_no_dupes() {
        let browsers = get_installed_web_browsers();
        let mut lower: Vec<String> = browsers.iter().map(|b| b.to_lowercase()).collect();
        let before = lower.len();
        lower.dedup();
        assert_eq!(before, lower.len());
    }

    #[test]
    fn flash_invalid_hwnd_is_false() {
        assert!(!flash_window_ex(0, true));
    }

    #[test]
    fn net_framework_checks_do_not_panic() {
        let _ = check_net_framework4_installed(true);
        let _ = check_net_framework4_installed(false);
        let _ = check_net_framework35_installed();
    }

    #[test]
    fn resolve_missing_shortcut_errors() {
        assert!(resolve_shortcut("Z:\\definitely\\missing\\file.lnk").is_err());
    }
}
