//! Port of `Klocman.Tools.RegistryTools` (C# `Tools/RegistryTools.cs`).

use std::fs;
use std::io;
use std::path::Path;

use winreg::enums::*;
use winreg::{RegKey, RegValue};

use super::process_tools;

pub const ERROR_FILE_NOT_EXIST: &str = "Path does not point to a valid .reg file";
pub const ERROR_PATH_EMPTY: &str = "Path cannot be empty or null";
pub const ERROR_POINTS_AT_ROOT: &str = "Path cannot point to a root key";
pub const ERROR_REMOVE_DEFAULT: &str = "Cannot remove the default value";

const HKLM_SHORT: &str = "HKLM";
const HKLM: &str = "HKEY_LOCAL_MACHINE";
const HKCR: &str = "HKEY_CLASSES_ROOT";
const HKCR_SHORT: &str = "HKCR";
const HKCU: &str = "HKEY_CURRENT_USER";
const HKCU_SHORT: &str = "HKCU";
const HKU: &str = "HKEY_USERS";
const HKU_SHORT: &str = "HKUS";
const HKU_SHORT2: &str = "HKU";
const HKCC: &str = "HKEY_CURRENT_CONFIG";
const HKCC_SHORT: &str = "HKCC";

/// `RegistryTools.GetKeyRoot`.
pub fn get_key_root(full_path: Option<&str>, short_style: bool) -> Result<String, String> {
    let full_path = full_path.ok_or("Value cannot be null. (Parameter 'fullPath')")?;
    if full_path.chars().count() < 3 {
        return Err("Path is too short/invalid".to_string());
    }
    let first_splitter = full_path.find('\\').unwrap_or(full_path.len());
    let root_name = full_path[..first_splitter].to_uppercase();
    match root_name.as_str() {
        r if r == HKLM || r == HKLM_SHORT => {
            Ok(if short_style { HKLM_SHORT } else { HKLM }.to_string())
        }
        r if r == HKCR || r == HKCR_SHORT => {
            Ok(if short_style { HKCR_SHORT } else { HKCR }.to_string())
        }
        r if r == HKCU || r == HKCU_SHORT => {
            Ok(if short_style { HKCU_SHORT } else { HKCU }.to_string())
        }
        r if r == HKU || r == HKU_SHORT || r == HKU_SHORT2 => {
            Ok(if short_style { HKU_SHORT } else { HKU }.to_string())
        }
        r if r == HKCC || r == HKCC_SHORT => {
            Ok(if short_style { HKCC_SHORT } else { HKCC }.to_string())
        }
        _ => Err("Path root is invalid or missing".to_string()),
    }
}

/// `RegistryTools.StripKeyRoot`.
pub fn strip_key_root(full_path: Option<&str>) -> Result<String, String> {
    let full_path = full_path.ok_or("Value cannot be null. (Parameter 'fullPath')")?;
    if full_path.chars().count() < 4 {
        return Err("Path is too short/invalid".to_string());
    }
    let first_splitter = full_path.find('\\').unwrap_or(full_path.len());
    if first_splitter >= full_path.chars().count() - 1 {
        Ok(String::new())
    } else {
        let byte_pos = full_path
            .char_indices()
            .nth(first_splitter + 1)
            .map(|(i, _)| i)
            .unwrap_or(full_path.len());
        Ok(full_path[byte_pos..].to_string())
    }
}

fn root_hive(full_path: &str) -> Result<RegKey, String> {
    match get_key_root(Some(full_path), true)?.as_str() {
        HKLM_SHORT => Ok(RegKey::predef(HKEY_LOCAL_MACHINE)),
        HKCR_SHORT => Ok(RegKey::predef(HKEY_CLASSES_ROOT)),
        HKCU_SHORT => Ok(RegKey::predef(HKEY_CURRENT_USER)),
        HKU_SHORT => Ok(RegKey::predef(HKEY_USERS)),
        HKCC_SHORT => Ok(RegKey::predef(HKEY_CURRENT_CONFIG)),
        _ => Err("Path root is invalid or missing".to_string()),
    }
}

/// `RegistryTools.OpenRegistryKey(fullPath, writable)`.
pub fn open_registry_key(full_path: &str, writable: bool) -> io::Result<RegKey> {
    if full_path.chars().count() < 4 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Path is too short/invalid",
        ));
    }
    let root = root_hive(full_path)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    let sub = strip_key_root(Some(full_path))
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    if sub.is_empty() {
        return Ok(root);
    }
    let flags = if writable {
        KEY_READ | KEY_WRITE
    } else {
        KEY_READ
    };
    root.open_subkey_with_flags(&sub, flags)
}

/// `RegistryTools.OpenRegistryKey(fullPath)` read-only.
pub fn open_registry_key_read(full_path: &str) -> io::Result<RegKey> {
    open_registry_key(full_path, false)
}

/// `RegistryTools.OpenRegistryKey(fullPath, writable, ignoreAccessExceptions)`.
pub fn open_registry_key_ignore_access(
    full_path: &str,
    writable: bool,
) -> io::Result<Option<RegKey>> {
    match open_registry_key(full_path, writable) {
        Ok(k) => Ok(Some(k)),
        Err(e)
            if matches!(
                e.raw_os_error(),
                Some(5) /* ERROR_ACCESS_DENIED */
            ) || e.kind() == io::ErrorKind::PermissionDenied =>
        {
            Ok(None)
        }
        Err(e) => Err(e),
    }
}

/// `RegistryTools.CreateSubKeyRecursively`.
pub fn create_sub_key_recursively(full_path: &str) -> io::Result<RegKey> {
    if full_path.chars().count() < 4 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Path is too short/invalid",
        ));
    }
    let root = root_hive(full_path)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    let sub = strip_key_root(Some(full_path))
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    let mut key = root;
    for part in sub.split(['\\', '/']).filter(|s| !s.is_empty()) {
        key = key.create_subkey(part)?.0;
    }
    Ok(key)
}

fn recurse_copy_key(source: &RegKey, destination: &RegKey) -> io::Result<()> {
    for value_name in source.enum_values().filter_map(|r| r.ok()) {
        let name = value_name.0;
        let raw = source.get_raw_value(&name)?;
        destination.set_raw_value(&name, &raw)?;
    }
    for sub_name in source.enum_keys().filter_map(|r| r.ok()) {
        let (dest_sub, _) = destination.create_subkey(&sub_name)?;
        let src_sub = source.open_subkey_with_flags(&sub_name, KEY_READ | KEY_WRITE)?;
        recurse_copy_key(&src_sub, &dest_sub)?;
    }
    Ok(())
}

/// `RegistryTools.CopySubKey(parentKey, subKeyName, newParentKey, newSubKeyName)`.
pub fn copy_sub_key(
    parent_key: &RegKey,
    sub_key_name: &str,
    new_parent_key: &RegKey,
    new_sub_key_name: &str,
) -> io::Result<()> {
    let (destination, _) = new_parent_key.create_subkey(new_sub_key_name)?;
    let source = parent_key.open_subkey_with_flags(sub_key_name, KEY_READ | KEY_WRITE)?;
    recurse_copy_key(&source, &destination)
}

/// `RegistryTools.CopySubKey(parentKey, subKeyName, newSubKeyName)`.
pub fn copy_sub_key_same_parent(
    parent_key: &RegKey,
    sub_key_name: &str,
    new_sub_key_name: &str,
) -> io::Result<()> {
    copy_sub_key(parent_key, sub_key_name, parent_key, new_sub_key_name)
}

/// `RegistryTools.RenameSubKey`.
pub fn rename_sub_key(parent_key: &RegKey, sub_key_name: &str, new_sub_key_name: &str) -> io::Result<()> {
    copy_sub_key_same_parent(parent_key, sub_key_name, new_sub_key_name)?;
    parent_key.delete_subkey_all(sub_key_name)
}

/// `RegistryTools.MoveSubKey`.
pub fn move_sub_key(
    parent_key: &RegKey,
    sub_key_name: &str,
    new_parent_key: &RegKey,
    new_sub_key_name: &str,
) -> io::Result<()> {
    copy_sub_key(parent_key, sub_key_name, new_parent_key, new_sub_key_name)?;
    parent_key.delete_subkey_all(sub_key_name)
}

/// `RegistryTools.RemoveRegistryKey`.
pub fn remove_registry_key(full_registry_path: &str) -> Result<(), String> {
    if full_registry_path.is_empty() {
        return Err(ERROR_PATH_EMPTY.to_string());
    }
    if full_registry_path.matches('\\').count() < 2 {
        return Err(ERROR_POINTS_AT_ROOT.to_string());
    }
    // Path.GetDirectoryName / Path.GetFileName
    let trimmed = full_registry_path.trim_end_matches('\\');
    let (parent, name) = match trimmed.rfind('\\') {
        Some(i) => (&trimmed[..i], &trimmed[i + 1..]),
        None => return Ok(()),
    };
    if let Ok(key) = open_registry_key(parent, true) {
        let exists = key
            .enum_keys()
            .filter_map(|r| r.ok())
            .any(|k| k.eq_ignore_ascii_case(name));
        if exists {
            let _ = key.delete_subkey_all(name);
        }
    }
    Ok(())
}

/// `RegistryTools.RemoveRegistryValue`.
pub fn remove_registry_value(full_registry_path: &str, value_name: &str) -> Result<(), String> {
    if full_registry_path.is_empty() {
        return Err(ERROR_PATH_EMPTY.to_string());
    }
    if value_name.is_empty() {
        return Err(ERROR_REMOVE_DEFAULT.to_string());
    }
    if full_registry_path.matches('\\').count() < 2 {
        return Err(ERROR_POINTS_AT_ROOT.to_string());
    }
    if let Ok(key) = open_registry_key(full_registry_path, true) {
        let _ = key.delete_value(value_name);
    }
    Ok(())
}

fn run_regedit_command(command: &str) -> io::Result<()> {
    process_tools::safe_kill_process("regedit").ok();
    let mut child = std::process::Command::new("regedit.exe")
        .arg(command)
        .spawn()?;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(50);
    loop {
        match child.try_wait()? {
            Some(status) => {
                if status.code().unwrap_or(-1) != 0 {
                    return Err(io::Error::other(format!(
                        "regedit.exe returned error code: {}",
                        status.code().unwrap_or(-1)
                    )));
                }
                return Ok(());
            }
            None => {
                if std::time::Instant::now() >= deadline {
                    let _ = child.kill();
                    return Err(io::Error::other("regedit.exe failed to execute properly"));
                }
                std::thread::sleep(std::time::Duration::from_millis(25));
            }
        }
    }
}

/// `RegistryTools.AddRegToRegistry`.
pub fn add_reg_to_registry(full_filename: &str, silent: bool) -> io::Result<()> {
    let lower = full_filename.to_lowercase();
    if !Path::new(full_filename).exists() || !lower.ends_with(".reg") {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, ERROR_FILE_NOT_EXIST));
    }
    let prefix = if silent { "/s " } else { "" };
    run_regedit_command(&format!("{prefix}\"{full_filename}\""))
}

fn export_registry_helper(registry_path: &str) -> Option<Vec<String>> {
    // Check if key exists.
    let _ = open_registry_key(registry_path, false).ok()?;
    let temp = std::env::temp_dir();
    let temp_dir = temp.join("BCU");
    fs::create_dir_all(&temp_dir).ok()?;
    let temp_file = temp_dir.join("tempBackup.reg");
    let _ = fs::remove_file(&temp_file);
    let result = run_regedit_command(&format!(
        "/e \"{}\" \"{}\"",
        temp_file.display(),
        registry_path
    ))
    .ok()
    .and_then(|_| fs::read(&temp_file).ok())
    .map(|bytes| decode_utf16_lines(&bytes));
    let _ = fs::remove_file(&temp_file);
    result
}

fn decode_utf16_lines(bytes: &[u8]) -> Vec<String> {
    if bytes.len() < 2 {
        return Vec::new();
    }
    // Encoding.Unicode = UTF-16LE (File.ReadAllLines detects BOM or defaults to UTF8 in .NET,
    // but Encoding.Unicode is passed explicitly by the C#).
    let mut units = Vec::with_capacity(bytes.len() / 2);
    let mut i = 0;
    if bytes.len() >= 2 && bytes[0] == 0xFF && bytes[1] == 0xFE {
        i = 2;
    }
    while i + 1 < bytes.len() {
        units.push(u16::from_le_bytes([bytes[i], bytes[i + 1]]));
        i += 2;
    }
    let s = String::from_utf16_lossy(&units);
    s.lines().map(|l| l.to_string()).collect()
}

fn encode_utf16_with_bom(s: &str) -> Vec<u8> {
    let mut out = vec![0xFF, 0xFE];
    for u in s.encode_utf16() {
        out.extend_from_slice(&u.to_le_bytes());
    }
    out
}

/// `RegistryTools.ExportRegistry(outputFileName, registryPath)`.
pub fn export_registry(output_file_name: &str, registry_path: &str) -> io::Result<()> {
    run_regedit_command(&format!("/e \"{output_file_name}\" \"{registry_path}\""))
}

/// `RegistryTools.ExportRegistry(outputFileName, registryPaths)`.
pub fn export_registry_multi(
    output_file_name: &str,
    registry_paths: &[String],
) -> io::Result<bool> {
    let mut result: Vec<String> = Vec::new();
    let mut first_pass = true;
    for reg_path in registry_paths {
        let Some(output) = export_registry_helper(reg_path) else {
            continue;
        };
        if output.len() < 2 {
            continue;
        }
        let output: Vec<String> = if !first_pass {
            output[1..].to_vec()
        } else {
            output
        };
        first_pass = false;
        result.extend(output);
    }
    if result.len() < 2 {
        return Ok(false);
    }
    let text = result.join("\r\n") + "\r\n";
    fs::write(output_file_name, encode_utf16_with_bom(&text))?;
    Ok(true)
}

/// `RegistryTools.ExportRegistryStringValues`.
pub fn export_registry_string_values(
    output_file_name: &str,
    containing_key_path: &str,
    values: &[(String, String)],
) -> io::Result<()> {
    let mut builder = String::new();
    builder.push_str("Windows Registry Editor Version 5.00\r\n");
    for (key, value) in values {
        builder.push_str("\r\n");
        builder.push_str(&format!("[{containing_key_path}]"));
        builder.push_str("\r\n");
        builder.push_str(&format!(
            "\"{}\"=\"{}\"",
            key,
            value.replace('\\', "\\\\").replace('"', "\\\"")
        ));
        builder.push_str("\r\n");
    }
    fs::write(output_file_name, builder)
}

/// `RegistryTools.OpenRegKeyInRegedit`.
pub fn open_reg_key_in_regedit(registry_path: &str) -> io::Result<()> {
    let inner = || -> io::Result<()> {
        if !process_tools::safe_kill_process("regedit").unwrap_or(false) {
            return Err(io::Error::other(
                "Could not close running instance of Regedit",
            ));
        }
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let settings = hkcu
            .create_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Applets\\Regedit")
            .map_err(|e| io::Error::other(format!("Failed to set the last user registry key: {e}")))?
            .0;
        settings
            .set_value("LastKey", &registry_path)
            .map_err(|e| io::Error::other(format!("Failed to set the last user registry key: {e}")))?;
        std::process::Command::new("regedit.exe").spawn()?;
        Ok(())
    };
    inner().map_err(|e| io::Error::other(format!("Failed to open regedit.exe: {e}")))
}

/// Convenience for tests: build a `RegValue` of type REG_SZ (used by callers).
pub fn reg_sz_value(s: &str) -> RegValue<'static> {
    let mut bytes = Vec::with_capacity((s.len() + 1) * 2);
    for u in s.encode_utf16().chain(std::iter::once(0)) {
        bytes.extend_from_slice(&u.to_le_bytes());
    }
    RegValue {
        bytes: bytes.into(),
        vtype: REG_SZ,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_root_and_strip() {
        assert_eq!(get_key_root(Some("HKLM\\Software\\Test"), false).unwrap(), "HKEY_LOCAL_MACHINE");
        assert_eq!(get_key_root(Some("hklm\\Software"), true).unwrap(), "HKLM");
        assert_eq!(get_key_root(Some("HKCU\\Software"), true).unwrap(), "HKCU");
        assert_eq!(get_key_root(Some("HKUS\\S-1"), false).unwrap(), "HKEY_USERS");
        assert_eq!(get_key_root(Some("HKU\\S-1"), true).unwrap(), "HKUS");
        assert!(get_key_root(Some("XX\\a"), false).is_err());
        assert!(get_key_root(Some("HK"), false).is_err());
        assert_eq!(strip_key_root(Some("HKLM\\Software\\Test")).unwrap(), "Software\\Test");
        assert_eq!(strip_key_root(Some("HKLM\\")).unwrap(), "");
        assert_eq!(strip_key_root(Some("HKLM")).unwrap(), "");
        assert!(strip_key_root(Some("HK\\")).is_err());
    }

    #[test]
    fn remove_validation() {
        assert_eq!(remove_registry_key(""), Err(ERROR_PATH_EMPTY.to_string()));
        assert_eq!(
            remove_registry_key("HKLM\\Software"),
            Err(ERROR_POINTS_AT_ROOT.to_string())
        );
        assert_eq!(remove_registry_value("HKLM\\Software", ""), Err(ERROR_REMOVE_DEFAULT.to_string()));
        assert_eq!(
            remove_registry_value("HKLM\\Software", "x"),
            Err(ERROR_POINTS_AT_ROOT.to_string())
        );
        // Missing key removal is a silent no-op like the C#.
        assert!(remove_registry_key("HKCU\\Software\\BCU_Port_Not_Existing\\Sub").is_ok());
    }

    #[test]
    fn create_copy_and_cleanup() {
        let base = "HKCU\\Software\\BCU_Port_Test_RegistryTools";
        let sub = format!("{base}\\Source");
        let copy = format!("{base}\\Copy");
        remove_registry_key(&copy).ok();
        remove_registry_key(&sub).ok();
        remove_registry_key(&base).ok();

        let key = create_sub_key_recursively(&sub).unwrap();
        key.set_raw_value("v", &reg_sz_value("hello")).unwrap();
        key.set_value("s", &"world").unwrap();
        let child = key.create_subkey("Child").unwrap().0;
        child.set_value("n", &42u32).unwrap();

        let parent = create_sub_key_recursively(&base).unwrap();
        copy_sub_key_same_parent(&parent, "Source", "Copy").unwrap();
        let copied = open_registry_key(&copy, false).unwrap();
        assert_eq!(copied.get_value::<String, _>("s").unwrap(), "world");
        let c2 = copied.open_subkey("Child").unwrap();
        assert_eq!(c2.get_value::<u32, _>("n").unwrap(), 42);

        rename_sub_key(&parent, "Copy", "Renamed").unwrap();
        assert!(open_registry_key(&format!("{base}\\Renamed"), false).is_ok());
        assert!(open_registry_key(&copy, false).is_err());

        let _ = remove_registry_value(&base, "v");
        assert!(parent.get_value::<String, _>("v").is_err());

        let _ = remove_registry_key(&base);
        assert!(open_registry_key(&base, false).is_err());
    }

    #[test]
    fn export_values_roundtrip() {
        let dir = std::env::temp_dir().join("bcu_port_registry_test");
        let _ = fs::create_dir_all(&dir);
        let file = dir.join("values.reg");
        export_registry_string_values(
            &file.to_string_lossy(),
            "HKEY_CLASSES_ROOT\\Test",
            &[("a".to_string(), "c:\\x \"y\"".to_string())],
        )
        .unwrap();
        let text = fs::read_to_string(&file).unwrap();
        assert_eq!(
            text,
            "Windows Registry Editor Version 5.00\r\n\r\n[HKEY_CLASSES_ROOT\\Test]\r\n\"a\"=\"c:\\\\x \\\"y\\\"\"\r\n"
        );
        let _ = fs::remove_file(&file);
        let _ = fs::remove_dir(&dir);
    }

    #[test]
    fn add_reg_validation() {
        assert!(add_reg_to_registry("Z:\\nope.reg", true).is_err());
        let reg = std::env::temp_dir().join("bcu_port_notareg.txt");
        fs::write(&reg, b"x").unwrap();
        assert!(add_reg_to_registry(&reg.to_string_lossy(), true).is_err());
        let _ = fs::remove_file(&reg);
    }
}
