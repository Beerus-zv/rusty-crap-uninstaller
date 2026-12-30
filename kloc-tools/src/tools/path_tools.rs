//! Port of `Klocman.Tools.PathTools` (C# `Tools/PathTools.cs`).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;

use crate::extensions::string_ext;

/// C# `PathTools.PathTrimChars` verbatim.
pub const PATH_TRIM_CHARS: &[char] = &[
    '\\', '/', '"', '\u{0020}', '\u{00A0}', '\u{1680}', '\u{2000}', '\u{2001}', '\u{2002}',
    '\u{2003}', '\u{2004}', '\u{2005}', '\u{2006}', '\u{2007}', '\u{2008}', '\u{2009}', '\u{200A}',
    '\u{202F}', '\u{205F}', '\u{3000}', '\u{2028}', '\u{2029}', '\u{0009}', '\u{000A}', '\u{000B}',
    '\u{000C}', '\u{000D}', '\u{0085}',
];

fn safe_normalize(path: &str) -> String {
    string_ext::safe_normalize(path, string_ext::NormalizationForm::FormC)
        .unwrap_or_else(|_| path.to_string())
}

/// `PathTools.NormalizePath`. `NULL_PATH` models the C# null input.
pub fn normalize_path(path: Option<&str>) -> Result<String, &'static str> {
    let p = path.ok_or("Value cannot be null. (Parameter 'path1')")?;
    Ok(safe_normalize(p)
        .trim_matches(|c| PATH_TRIM_CHARS.contains(&c))
        .to_string())
}

/// `PathTools.GetDirectory`.
pub fn get_directory(full_path: &str) -> String {
    let trimmed = full_path
        .trim_end_matches(['"', ' ', '\\'])
        .trim_start_matches(['"', ' ']);
    if let Some(index) = trimmed.rfind('\\') {
        if index < trimmed.len() {
            return trimmed[..index].to_string();
        }
    }
    String::new()
}

/// `PathTools.GetName`.
pub fn get_name(full_path: &str) -> String {
    let trimmed = full_path.trim_end_matches(['"', ' ', '\\']);
    if let Some(index) = trimmed.rfind('\\') {
        let start = index + 1;
        if start < trimmed.len() {
            return trimmed[start..].to_string();
        }
    }
    String::new()
}

/// .NET `Path.GetFullPath` best-effort equivalent: resolves a path against
/// the current directory without touching the filesystem. Returns None when
/// the input is empty or contains NUL.
fn get_full_path(path: &str) -> Option<String> {
    if path.is_empty() || path.contains('\0') {
        return None;
    }
    let p = path.replace('/', "\\");
    let bytes = p.as_bytes();
    let rooted = (bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && bytes[2] == b'\\')
        || p.starts_with("\\\\");
    let joined = if rooted {
        p
    } else {
        let cwd = std::env::current_dir().ok()?.to_string_lossy().to_string();
        format!("{}\\{}", cwd.trim_end_matches('\\'), p)
    };
    // Collapse "." and ".." segments while preserving the root.
    let prefix_len = if joined.as_bytes().get(1) == Some(&b':') { 2 } else { 2 };
    let (root, rest) = joined.split_at(prefix_len);
    let mut parts: Vec<&str> = Vec::new();
    for seg in rest.split('\\') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    let mut out = String::from(root);
    for p in parts {
        out.push('\\');
        out.push_str(p);
    }
    if root.ends_with('\\') && root.len() == 2 {
        // already has slash after drive
    } else if out.len() == 2 && out.as_bytes()[1] == b':' {
        out.push('\\');
    }
    Some(out)
}

/// `PathTools.GetPathUpToLevel(path, maxLevel)`.
pub fn get_path_up_to_level(path: &str, max_level: i32) -> String {
    get_path_up_to_level_ex(path, max_level, false)
}

/// `PathTools.GetPathUpToLevel(path, maxLevel, containsFilename)`.
pub fn get_path_up_to_level_ex(path: &str, max_level: i32, contains_filename: bool) -> String {
    if path.is_empty() {
        return String::new();
    }
    let directory = if contains_filename {
        // Path.GetDirectoryName
        let p = path.replace('/', "\\");
        match p.rfind('\\') {
            Some(0) if p.as_bytes().get(1) == Some(&b':') => p[..3].to_string(),
            Some(i) => p[..i].to_string(),
            None => String::new(),
        }
    } else {
        match get_full_path(path) {
            Some(v) => v,
            None => return String::new(),
        }
    };
    if directory.is_empty() {
        return String::new();
    }
    let parts: Vec<&str> = directory.split('\\').filter(|s| !s.is_empty()).collect();
    if !parts.is_empty() {
        let mut result = String::new();
        let mut i: usize = 0;
        let limit: i64 = max_level as i64 + 1;
        while (i as i64) < limit && i < parts.len() {
            result.push_str(parts[i]);
            result.push('\\');
            i += 1;
        }
        return result;
    }
    String::new()
}

/// `PathTools.GetWindowsDirectory`: `SystemRoot` or `windir`, None if unset.
pub fn get_windows_directory() -> Option<PathBuf> {
    for var in ["SystemRoot", "windir"] {
        if let Ok(v) = std::env::var(var) {
            if !v.is_empty() {
                return Some(PathBuf::from(v));
            }
        }
    }
    None
}

/// `PathTools.PathToNormalCase`.
pub fn path_to_normal_case(path: &str) -> String {
    let normalized = safe_normalize(path);
    let normalized = normalized.trim_matches(|c| PATH_TRIM_CHARS.contains(&c));
    let parts: Vec<&str> = normalized.split('\\').filter(|s| !s.is_empty()).collect();
    if parts.is_empty() {
        return String::new();
    }
    let mut result = String::new();
    for part in parts {
        let lower = part.to_lowercase();
        let mut chars = lower.chars();
        match chars.next() {
            Some(first) => {
                let up: String = first.to_uppercase().collect();
                result.push_str(&up);
                result.push_str(chars.as_str());
                result.push('\\');
            }
            None => {}
        }
    }
    result
}

/// `PathTools.PathsEqual(string, string)`.
pub fn paths_equal(path1: &str, path2: &str) -> bool {
    if path1.is_empty() || path2.is_empty() {
        return false;
    }
    // ASCII input is unchanged by replacement/NFC normalization, so skip the
    // allocating normalize pass on the common path.
    if path1.is_ascii() && path2.is_ascii() {
        let a = path1.trim_matches(|c| PATH_TRIM_CHARS.contains(&c));
        let b = path2.trim_matches(|c| PATH_TRIM_CHARS.contains(&c));
        return a.eq_ignore_ascii_case(b);
    }
    let a = safe_normalize(path1);
    let b = safe_normalize(path2);
    let a = a.trim_matches(|c| PATH_TRIM_CHARS.contains(&c));
    let b = b.trim_matches(|c| PATH_TRIM_CHARS.contains(&c));
    a.eq_ignore_ascii_case(b) || a.to_lowercase() == b.to_lowercase()
}

/// `PathTools.SanitizeFileName`: regex `([invalid]*\.+$)|([invalid]+)` -> `_`.
pub fn sanitize_file_name(name: &str) -> String {
    // Path.GetInvalidFileNameChars on Windows: control 0..31, " < > | : * ? \ /
    let is_invalid = |c: char| -> bool {
        (c as u32) <= 0x1F || matches!(c, '"' | '<' | '>' | '|' | ':' | '*' | '?' | '\\' | '/')
    };
    let chars: Vec<char> = name.chars().collect();
    let mut out = String::with_capacity(name.len());
    let mut i = 0;
    while i < chars.len() {
        if is_invalid(chars[i]) {
            // Run of invalid chars, possibly followed by dots at the end of string.
            let mut j = i;
            while j < chars.len() && is_invalid(chars[j]) {
                j += 1;
            }
            let mut k = j;
            let mut trailing = false;
            while k < chars.len() && chars[k] == '.' {
                k += 1;
                trailing = true;
            }
            if trailing && k == chars.len() {
                out.push('_');
                i = k;
                continue;
            }
            out.push('_');
            i = j;
        } else if chars[i] == '.' {
            // Run of dots at end of string -> "_"
            let mut k = i;
            while k < chars.len() && chars[k] == '.' {
                k += 1;
            }
            if k == chars.len() {
                out.push('_');
                i = k;
            } else {
                for _ in i..k {
                    out.push('.');
                }
                i = k;
            }
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

/// `PathTools.GenerousCombine`.
pub fn generous_combine(path1: &str, path2: &str) -> Result<String, &'static str> {
    let p1 = normalize_path(Some(path1))?;
    let p2 = normalize_path(Some(path2))?;
    if p2.is_empty() {
        return Ok(p1);
    }
    if p1.is_empty() || is_path_rooted(&p2) {
        return Ok(p2);
    }
    Ok(format!("{p1}\\{p2}"))
}

fn is_path_rooted(p: &str) -> bool {
    let b = p.as_bytes();
    (b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\') || p.starts_with("\\\\")
}

/// `PathTools.GetFullPathOfExecutable` — PATH + current dir, then
/// `HKCU/HKLM Software\Microsoft\Windows\CurrentVersion\App Paths\<name>`.
pub fn get_full_path_of_executable(filename: &str) -> Option<String> {
    let mut paths: Vec<String> = vec![std::env::current_dir().ok()?.to_string_lossy().to_string()];
    if let Ok(p) = std::env::var("PATH") {
        paths.extend(p.split(';').filter(|s| !s.is_empty()).map(|s| s.to_string()));
    }
    for dir in &paths {
        let candidate = if dir.ends_with('\\') {
            format!("{dir}{filename}")
        } else {
            format!("{dir}\\{filename}")
        };
        if std::path::Path::new(&candidate).exists() {
            return Some(candidate);
        }
    }
    let exe = format!("Software\\Microsoft\\Windows\\CurrentVersion\\App Paths\\{filename}");
    for root in [
        winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER),
        winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE),
    ] {
        if let Ok(key) = root.open_subkey(&exe) {
            if let Ok(v) = key.get_value::<String, _>("") {
                return Some(v);
            }
            return None;
        }
    }
    None
}

fn volume_lookup() -> &'static Mutex<HashMap<String, String>> {
    static LOOKUP: std::sync::OnceLock<Mutex<HashMap<String, String>>> = std::sync::OnceLock::new();
    LOOKUP.get_or_init(|| Mutex::new(build_volume_lookup()))
}

#[cfg(windows)]
fn build_volume_lookup() -> HashMap<String, String> {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::Storage::FileSystem::GetVolumeNameForVolumeMountPointW;
    let mut out = HashMap::new();
    for letter in b'A'..=b'Z' {
        let root = format!("{}:\\", letter as char);
        let wide: Vec<u16> = std::ffi::OsStr::new(&root)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let mut vol = [0u16; 260];
        // SAFETY: root is NUL-terminated; vol is a 260-wide buffer.
        let ok = unsafe {
            GetVolumeNameForVolumeMountPointW(windows::core::PCWSTR(wide.as_ptr()), &mut vol)
        };
        if ok.is_ok() {
            let len = vol.iter().position(|&c| c == 0).unwrap_or(vol.len());
            let id = String::from_utf16_lossy(&vol[..len])
                .trim_end_matches(['\\', '/'])
                .to_string();
            if !id.is_empty() {
                out.insert(id, format!("{}:", letter as char));
            }
        }
    }
    out
}

#[cfg(not(windows))]
fn build_volume_lookup() -> HashMap<String, String> {
    HashMap::new()
}

/// `PathTools.ResolveVolumeIdToPath`.
pub fn resolve_volume_id_to_path(volume_path: &str) -> String {
    let lookup = volume_lookup().lock().unwrap_or_else(|e| e.into_inner());
    let mut result = volume_path.to_string();
    for (key, value) in lookup.iter() {
        result = replace_ignore_case(&result, key, value);
    }
    result
}

fn replace_ignore_case(haystack: &str, needle: &str, replacement: &str) -> String {
    if needle.is_empty() {
        return haystack.to_string();
    }
    let lower_h = haystack.to_lowercase();
    let lower_n = needle.to_lowercase();
    let mut out = String::new();
    let mut pos = 0;
    while let Some(idx) = lower_h[pos..].find(&lower_n) {
        let abs = pos + idx;
        out.push_str(&haystack[pos..abs]);
        out.push_str(replacement);
        pos = abs + needle.len();
    }
    out.push_str(&haystack[pos..]);
    out
}

/// `PathTools.GetAllEnvironmentPaths`: user + machine PATH, normalized,
/// full-path'd, distinct by lowercase.
pub fn get_all_environment_paths() -> Vec<String> {
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    let mut parts: Vec<String> = Vec::new();
    for (root, subkey) in [
        (HKEY_CURRENT_USER, "Environment"),
        (
            HKEY_LOCAL_MACHINE,
            "SYSTEM\\CurrentControlSet\\Control\\Session Manager\\Environment",
        ),
    ] {
        let key = winreg::RegKey::predef(root);
        if let Ok(k) = key.open_subkey(subkey) {
            if let Ok(v) = k.get_value::<String, _>("Path") {
                parts.extend(
                    v.split(';')
                        .filter(|s| !s.is_empty())
                        .map(|s| s.to_string()),
                );
            }
        }
    }
    let mut seen: Vec<String> = Vec::new();
    let mut out = Vec::new();
    for part in parts {
        let normalized = safe_normalize(&part);
        let normalized = normalized.trim_matches(|c| PATH_TRIM_CHARS.contains(&c));
        let full = match get_full_path(normalized) {
            Some(f) => f,
            None => continue,
        };
        let key = full.to_lowercase();
        if seen.contains(&key) {
            continue;
        }
        seen.push(key);
        out.push(full);
    }
    out
}

/// `PathTools.SubPathIsInsideBasePath`.
pub fn sub_path_is_inside_base_path(
    base_path: Option<&str>,
    sub_path: Option<&str>,
    normalize_filesystem_path: bool,
    include_exact_match: bool,
) -> bool {
    let Some(base) = base_path else { return false };
    let mut base = safe_normalize(base)
        .trim_matches(|c| PATH_TRIM_CHARS.contains(&c))
        .replace('\\', "/");
    if base.is_empty() {
        return false;
    }
    if normalize_filesystem_path {
        if let Some(f) = get_full_path(&base) {
            base = f.replace('\\', "/");
        }
    }
    let Some(sub) = sub_path else { return false };
    let mut sub = safe_normalize(sub)
        .trim_matches(|c| PATH_TRIM_CHARS.contains(&c))
        .replace('\\', "/");
    if sub.is_empty() {
        return false;
    }
    if normalize_filesystem_path {
        if let Some(f) = get_full_path(&sub) {
            sub = f.replace('\\', "/");
        }
    }
    let starts = sub
        .to_lowercase()
        .starts_with(&format!("{}/", base.to_lowercase()));
    let exact = include_exact_match && sub.to_lowercase() == base.to_lowercase();
    starts || exact
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn get_directory_and_name() {
        assert_eq!(get_directory("C:\\Program Files\\App"), "C:\\Program Files");
        assert_eq!(get_directory("\"C:\\App\" "), "C:");
        assert_eq!(get_directory("no-slash"), "");
        assert_eq!(get_name("C:\\Program Files\\App"), "App");
        assert_eq!(get_name("\"C:\\App\""), "App");
        assert_eq!(get_name("no-slash"), "");
    }

    #[test]
    fn normalize_and_equality() {
        assert_eq!(normalize_path(Some(" \"C:\\Path\\\" ")).unwrap(), "C:\\Path");
        assert_eq!(paths_equal("C:\\A\\B\\", "\"c:\\a\\b\""), true);
        assert_eq!(paths_equal("", "C:\\"), false);
        assert_eq!(paths_equal("C:\\a", "C:\\b"), false);
    }

    #[test]
    fn up_to_level() {
        assert_eq!(get_path_up_to_level("C:\\A\\B\\C", 1), "C:\\A\\");
        assert_eq!(get_path_up_to_level("C:\\A\\B\\C", 0), "C:\\");
        assert_eq!(get_path_up_to_level_ex("C:\\A\\B\\file.exe", 1, true), "C:\\A\\");
        assert_eq!(get_path_up_to_level("", 3), "");
    }

    #[test]
    fn normal_case() {
        assert_eq!(path_to_normal_case("C:\\PROGRAM FILES\\APP"), "C:\\Program files\\App\\");
        assert_eq!(path_to_normal_case(""), "");
    }

    #[test]
    fn sanitize_names() {
        assert_eq!(sanitize_file_name("a<b>c"), "a_b_c");
        assert_eq!(sanitize_file_name("name..."), "name_");
        assert_eq!(sanitize_file_name("plain.txt"), "plain.txt");
        assert_eq!(sanitize_file_name("a\"b|c"), "a_b_c");
    }

    #[test]
    fn generous_combine_cases() {
        assert_eq!(generous_combine("C:\\Base\\", "\\sub\\").unwrap(), "C:\\Base\\sub");
        assert_eq!(generous_combine("C:\\Base", "D:\\Other").unwrap(), "D:\\Other");
        assert_eq!(generous_combine("C:\\Base", "").unwrap(), "C:\\Base");
    }

    #[test]
    fn sub_path_cases() {
        assert!(sub_path_is_inside_base_path(Some("C:\\A"), Some("C:\\A\\B"), false, false));
        assert!(!sub_path_is_inside_base_path(Some("C:\\A"), Some("C:\\AB"), false, false));
        assert!(!sub_path_is_inside_base_path(Some("C:\\A"), Some("C:\\A"), false, false));
        assert!(sub_path_is_inside_base_path(Some("C:\\A"), Some("C:\\A"), false, true));
        assert!(!sub_path_is_inside_base_path(None, Some("C:\\A"), false, true));
        assert!(sub_path_is_inside_base_path(Some("C:\\A"), Some("c:/a/b"), false, false));
    }

    #[test]
    fn volume_resolution_smoke() {
        let sys = get_windows_directory();
        assert!(sys.is_some());
        let s = resolve_volume_id_to_path("C:\\Windows");
        assert!(s.to_lowercase().contains("windows"));
    }

    #[test]
    fn env_paths_are_full() {
        for p in get_all_environment_paths() {
            assert!(!p.is_empty());
        }
    }
}
