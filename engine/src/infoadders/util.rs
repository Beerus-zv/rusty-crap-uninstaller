//! Small `.NET` path/time helpers used by the InfoAdders.

use app_model::date_time::DateTimeValue;

/// .NET `Path.GetDirectoryName` (Windows semantics).
pub fn get_directory_name(path: &str) -> Option<String> {
    if path.is_empty() || path.contains('\0') {
        return None;
    }
    let mut end = path.len();
    while end > 0 && matches!(path.as_bytes()[end - 1], b'\\' | b'/') {
        if end == 3 && path.as_bytes()[1] == b':' {
            break;
        }
        if end == 2 && path.as_bytes()[0] == b'\\' && path.as_bytes()[1] == b'\\' {
            break;
        }
        end -= 1;
    }
    let trimmed = &path[..end];
    let idx = trimmed.rfind(['\\', '/'])?;
    if idx == 0 {
        return None;
    }
    if idx == 2 && trimmed.as_bytes()[1] == b':' {
        if trimmed.len() == 3 {
            return None;
        }
        return Some(trimmed[..3].to_string());
    }
    Some(trimmed[..idx].to_string())
}

/// .NET `Path.GetFileName`: text after the last directory separator, or the
/// whole string when none is present. Empty when the path ends in a separator.
pub fn get_file_name(path: &str) -> String {
    let idx = path.rfind(['\\', '/']);
    match idx {
        Some(i) => path[i + 1..].to_string(),
        None => path.to_string(),
    }
}

/// .NET Framework `Path.GetFileNameWithoutExtension`.
pub fn get_file_name_without_extension(path: &str) -> String {
    let name = get_file_name(path);
    let bytes = name.as_bytes();
    let mut i = bytes.len();
    while i > 0 {
        i -= 1;
        if bytes[i] == b'.' {
            if i < name.len() {
                return name[..i].to_string();
            }
        }
    }
    name
}

/// .NET `Path.HasExtension`.
pub fn has_extension(path: &str) -> bool {
    let bytes = path.as_bytes();
    let mut i = bytes.len();
    while i > 0 {
        i -= 1;
        match bytes[i] {
            b'.' => {
                if i < bytes.len() - 1 {
                    return true;
                }
            }
            b'\\' | b'/' | b':' => break,
            _ => {}
        }
    }
    false
}

/// .NET `Path.IsPathRooted` (Windows): leading separator or a drive colon.
pub fn is_path_rooted(path: &str) -> bool {
    let bytes = path.as_bytes();
    if bytes.is_empty() {
        return false;
    }
    if bytes[0] == b'\\' || bytes[0] == b'/' {
        return true;
    }
    bytes.len() >= 2 && bytes[1] == b':'
}

/// .NET `Path.Combine(path1, path2)`.
pub fn combine_path(path1: &str, path2: &str) -> String {
    if path2.is_empty() {
        return path1.to_string();
    }
    if is_path_rooted(path2) || path1.is_empty() {
        return path2.to_string();
    }
    if path1.ends_with('\\') || path1.ends_with('/') {
        format!("{path1}{path2}")
    } else {
        format!("{path1}\\{path2}")
    }
}

/// `new FileInfo(path).FullName` / `Path.GetFullPath`: absolute path with
/// separators normalized; falls back to the input when resolution fails.
pub fn full_path(path: &str) -> String {
    match std::path::absolute(path) {
        Ok(p) => p.to_string_lossy().into_owned(),
        Err(_) => path.to_string(),
    }
}

fn system_time_to_filetime(t: std::time::SystemTime) -> u64 {
    const EPOCH_DIFF: u64 = 116_444_736_000_000_000;
    match t.duration_since(std::time::UNIX_EPOCH) {
        Ok(d) => EPOCH_DIFF
            .saturating_add(d.as_secs().saturating_mul(10_000_000))
            .saturating_add((d.subsec_nanos() as u64) / 100),
        Err(_) => 0,
    }
}

/// `File.GetCreationTime(path)` (local time), `None` on error.
pub fn local_creation_time(path: &str) -> Option<DateTimeValue> {
    let meta = std::fs::metadata(path).ok()?;
    let created = meta.created().ok()?;
    Some(DateTimeValue::from_local_filetime(system_time_to_filetime(created)))
}

/// `Directory.GetLastWriteTime(path)` (local time), `None` on error.
pub fn local_last_write_time(path: &str) -> Option<DateTimeValue> {
    let meta = std::fs::metadata(path).ok()?;
    let modified = meta.modified().ok()?;
    Some(DateTimeValue::from_local_filetime(system_time_to_filetime(modified)))
}

/// C# `char`/string `Contains` (ordinal or ordinal ignore case).
pub fn contains_ignore_case(haystack: &str, needle: &str) -> bool {
    haystack.to_lowercase().contains(&needle.to_lowercase())
}

pub fn contains_ordinal(haystack: &str, needle: &str) -> bool {
    haystack.contains(needle)
}

pub fn equals_ignore_case(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// `Enumerable.StartsWith`/`EndsWith` with OrdinalIgnoreCase.
pub fn starts_with_ignore_case(value: &str, prefix: &str) -> bool {
    value.to_lowercase().starts_with(&prefix.to_lowercase())
}

pub fn ends_with_ignore_case(value: &str, suffix: &str) -> bool {
    value.to_lowercase().ends_with(&suffix.to_lowercase())
}
