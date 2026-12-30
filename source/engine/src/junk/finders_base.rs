//! Shared helpers from `UninstallTools/Junk/Finders/JunkCreatorBase.cs` and
//! the registry/path primitives the finders lean on.

use std::path::Path;
use std::sync::Arc;

use app_model::entry::ApplicationUninstallerEntry;
use app_model::junk::confidence::{ConfidenceRecords};
use app_model::junk::containers::{FileSystemJunk, FsJunkPath};
use app_model::junk::IJunkCreator;
use kloc_tools::extensions::registry_key_ext::get_string_safe_from_str;
use kloc_tools::extensions::string_ext::{self, Comparison};
use kloc_tools::tools::path_tools;
use winreg::enums::{REG_DWORD, REG_EXPAND_SZ, REG_QWORD, REG_SZ};
use winreg::RegKey;

/// `RegistryKeyExtensions.GetStringSafe` for a live key.
pub(crate) fn get_string_safe(key: &RegKey, name: Option<&str>) -> Option<String> {
    let lookup = name.unwrap_or("");
    let raw = key.get_raw_value(lookup).ok()?;
    let text = match raw.vtype {
        REG_SZ | REG_EXPAND_SZ => decode_reg_sz(&raw.bytes),
        REG_DWORD => {
            if raw.bytes.len() >= 4 {
                u32::from_le_bytes([raw.bytes[0], raw.bytes[1], raw.bytes[2], raw.bytes[3]]).to_string()
            } else {
                return None;
            }
        }
        REG_QWORD => {
            if raw.bytes.len() >= 8 {
                let mut b = [0u8; 8];
                b.copy_from_slice(&raw.bytes[..8]);
                u64::from_le_bytes(b).to_string()
            } else {
                return None;
            }
        }
        _ => "System.Byte[]".to_string(),
    };
    get_string_safe_from_str(Some(&text))
}

fn decode_reg_sz(bytes: &[u8]) -> String {
    let mut units = Vec::with_capacity(bytes.len() / 2);
    for chunk in bytes.chunks_exact(2) {
        units.push(u16::from_le_bytes([chunk[0], chunk[1]]));
    }
    if let Some(pos) = units.iter().position(|&u| u == 0) {
        units.truncate(pos);
    }
    String::from_utf16_lossy(&units)
}

/// `RegistryKey.GetValueNames`.
pub(crate) fn value_names(key: &RegKey) -> Vec<String> {
    key.enum_values()
        .filter_map(|r| r.ok())
        .map(|(name, _)| name)
        .collect()
}

/// `RegistryKey.GetSubKeyNames`.
pub(crate) fn subkey_names(key: &RegKey) -> Vec<String> {
    key.enum_keys().filter_map(|r| r.ok()).collect()
}

/// `Path.Combine` for the two-part joins used by the finders.
pub(crate) fn combine(a: &str, b: &str) -> String {
    if b.is_empty() {
        return a.to_string();
    }
    let b_rooted = b.starts_with('\\')
        || b.starts_with('/')
        || (b.len() >= 2 && b.as_bytes()[1] == b':');
    if b_rooted {
        return b.to_string();
    }
    if a.is_empty() {
        return b.to_string();
    }
    if a.ends_with('\\') || a.ends_with('/') {
        format!("{a}{b}")
    } else {
        format!("{a}\\{b}")
    }
}

/// `Path.GetFileName`.
pub(crate) fn file_name(path: &str) -> String {
    let trimmed = path.trim_end_matches(['\\', '/']);
    match trimmed.rfind(['\\', '/']) {
        Some(i) => trimmed[i + 1..].to_string(),
        None => trimmed.to_string(),
    }
}

/// `Path.GetFileNameWithoutExtension`.
pub(crate) fn name_without_extension(path: &str) -> String {
    let name = file_name(path);
    match name.rfind('.') {
        Some(i) => name[..i].to_string(),
        None => name,
    }
}

/// `Path.GetDirectoryName`. `None` where C# returns null.
pub(crate) fn directory_name(path: &str) -> Option<String> {
    if path.is_empty() {
        return None;
    }
    let trimmed = path.trim_end_matches(['\\', '/']);
    if trimmed.is_empty() {
        return None;
    }
    match trimmed.rfind(['\\', '/']) {
        Some(i) => {
            if i == 0 {
                return None;
            }
            let parent = &trimmed[..i];
            if parent.len() == 2 && parent.as_bytes()[1] == b':' {
                Some(format!("{parent}\\"))
            } else {
                Some(parent.to_string())
            }
        }
        None => None,
    }
}

/// `Path.GetPathRoot`. `None` when .NET would throw on invalid input / no root.
pub(crate) fn path_root(path: &str) -> Option<String> {
    if path.is_empty() || path.contains('\0') {
        return None;
    }
    let b = path.as_bytes();
    if b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' {
        if b.len() >= 3 && (b[2] == b'\\' || b[2] == b'/') {
            return Some(format!("{}:\\", b[0] as char));
        }
        return Some(format!("{}:", b[0] as char));
    }
    if path.starts_with("\\\\") {
        // UNC: \\server\share
        let rest = &path[2..];
        let mut parts = rest.split(['\\', '/']);
        let server = parts.next().unwrap_or("");
        let share = parts.next().unwrap_or("");
        if server.is_empty() {
            return None;
        }
        return Some(if share.is_empty() {
            format!("\\\\{server}")
        } else {
            format!("\\\\{server}\\{share}")
        });
    }
    if path.starts_with('\\') || path.starts_with('/') {
        return Some("\\".to_string());
    }
    None
}

/// `Path.GetFullPath` best effort: returns the lexically normalized absolute
/// path or `None` when .NET would throw.
pub(crate) fn full_path(path: &str) -> Option<String> {
    if path.is_empty() || path.contains('\0') || path.contains('"') {
        return None;
    }
    if path.chars().any(|c| matches!(c, '<' | '>' | '|')) {
        return None;
    }
    std::path::absolute(Path::new(path))
        .ok()
        .map(|p| p.to_string_lossy().to_string())
}

/// `JunkCreatorBase.GetOtherInstallLocations`.
pub(crate) fn get_other_install_locations(
    all_uninstallers: &[ApplicationUninstallerEntry],
    target: &ApplicationUninstallerEntry,
) -> Vec<String> {
    all_uninstallers
        .iter()
        .filter(|x| x.instance_id != target.instance_id)
        .filter_map(|x| x.install_location())
        .filter(|x| !x.is_empty())
        .map(str::to_string)
        .collect()
}

/// `JunkCreatorBase.CheckIfDirIsStillUsed`.
pub(crate) fn check_if_dir_is_still_used(location: &str, other: &[String]) -> bool {
    !location.is_empty()
        && other.iter().any(|x| {
            string_ext::starts_with(
                x.trim_end_matches('\\'),
                location,
                Comparison::InvariantIgnoreCase,
            )
        })
}

/// `JunkCreatorBase.GetJunkNodeFromLocation`.
pub(crate) fn get_junk_node_from_location(
    other_locations: &[String],
    directory: &str,
    target: &Arc<ApplicationUninstallerEntry>,
    source: Arc<dyn IJunkCreator>,
) -> Option<Arc<FileSystemJunk>> {
    let full = full_path(directory)?;
    let windows_dir = path_tools::get_windows_directory()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();
    if !windows_dir.is_empty()
        && string_ext::contains_with(&full, &windows_dir, Comparison::CurrentCulture)
    {
        return None;
    }
    if !Path::new(&full).is_dir() {
        return None;
    }
    if directory_name(&full).is_none() {
        return None;
    }
    let node = Arc::new(FileSystemJunk::new(
        FsJunkPath::Directory(full.clone()),
        Some(target.clone()),
        source,
    ));
    node.base.confidence.add_record(ConfidenceRecords::EXPLICIT_CONNECTION);
    if check_if_dir_is_still_used(&full, other_locations) {
        node.base.confidence.add_record(ConfidenceRecords::DIRECTORY_STILL_USED);
    }
    Some(node)
}

/// `Guid` to the `(d1, d2, d3, d4)` tuple `known_folders` expects.
pub(crate) fn guid_bytes_to_tuple(g: &[u8; 16]) -> (u32, u16, u16, [u8; 8]) {
    (
        u32::from_le_bytes([g[0], g[1], g[2], g[3]]),
        u16::from_le_bytes([g[4], g[5]]),
        u16::from_le_bytes([g[6], g[7]]),
        [g[8], g[9], g[10], g[11], g[12], g[13], g[14], g[15]],
    )
}

/// `Environment.ExpandEnvironmentVariables`.
pub(crate) fn expand_env_vars(input: &str) -> String {
    crate::startup::task::expand_env_vars(input)
}

/// New `Arc<dyn IJunkCreator>` used as the `this` source on produced junk.
pub(crate) fn source_of<T: IJunkCreator + Default + 'static>() -> Arc<dyn IJunkCreator> {
    Arc::new(T::default())
}


