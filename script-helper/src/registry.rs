//! Typed registry reads matching `Microsoft.Win32.RegistryKey.GetValue`.

use std::io;

use winreg::RegKey;
use winreg::RegValue;
use winreg::enums::{
    REG_BINARY, REG_DWORD, REG_DWORD_BIG_ENDIAN, REG_EXPAND_SZ, REG_MULTI_SZ, REG_QWORD, REG_SZ,
};

const ERROR_FILE_NOT_FOUND: i32 = 2;

/// The managed object types `RegistryKey.GetValue` can return for the value
/// kinds the tweaks inspect.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegData {
    Int(i32),
    Long(i64),
    String(String),
    MultiString(String),
    Binary,
    Other,
}

impl RegData {
    fn from_value(value: RegValue<'_>) -> Self {
        let bytes = value.bytes.as_ref();
        match value.vtype {
            REG_DWORD => {
                let raw = bytes
                    .get(0..4)
                    .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
                    .unwrap_or(0);
                RegData::Int(raw as i32)
            }
            REG_DWORD_BIG_ENDIAN => {
                let raw = bytes
                    .get(0..4)
                    .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
                    .unwrap_or(0);
                RegData::Int(raw as i32)
            }
            REG_QWORD => {
                let raw = bytes
                    .get(0..8)
                    .map(|b| {
                        u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]])
                    })
                    .unwrap_or(0);
                RegData::Long(raw as i64)
            }
            REG_SZ | REG_EXPAND_SZ => RegData::String(decode_string(bytes)),
            REG_MULTI_SZ => {
                let mut text = decode_string(bytes);
                text = text.replace('\u{0}', "\n");
                while text.ends_with('\n') {
                    text.pop();
                }
                RegData::MultiString(text)
            }
            REG_BINARY => RegData::Binary,
            _ => RegData::Other,
        }
    }

    /// Mirrors `object.ToString()` on the managed value returned by `GetValue`.
    pub fn to_dotnet_string(&self) -> String {
        match self {
            RegData::Int(value) => value.to_string(),
            RegData::Long(value) => value.to_string(),
            RegData::String(value) => value.clone(),
            RegData::MultiString(value) => value.clone(),
            RegData::Binary => "System.Byte[]".to_string(),
            RegData::Other => "System.Object".to_string(),
        }
    }

    /// Mirrors the C# `(int)value` cast: only a boxed `int` succeeds.
    pub fn as_cast_int(&self) -> Option<i32> {
        match self {
            RegData::Int(value) => Some(*value),
            _ => None,
        }
    }
}

fn decode_string(bytes: &[u8]) -> String {
    let mut units = Vec::with_capacity(bytes.len() / 2);
    for chunk in bytes.chunks_exact(2) {
        units.push(u16::from_le_bytes([chunk[0], chunk[1]]));
    }
    let mut text = String::from_utf16_lossy(&units);
    while text.ends_with('\u{0}') {
        text.pop();
    }
    text
}

fn is_not_found(error: &io::Error) -> bool {
    error.raw_os_error() == Some(ERROR_FILE_NOT_FOUND)
        || error.kind() == io::ErrorKind::NotFound
}

/// `RegistryKey.OpenSubKey(name)`: a missing key returns `null`, other errors
/// propagate.
pub fn open_subkey_optional(root: &RegKey, path: &str) -> io::Result<Option<RegKey>> {
    match root.open_subkey(path) {
        Ok(key) => Ok(Some(key)),
        Err(error) if is_not_found(&error) => Ok(None),
        Err(error) => Err(error),
    }
}

/// `RegistryKey.GetValue(name)`: missing values return `Ok(None)`.
pub fn get_value_optional(key: &RegKey, name: &str) -> io::Result<Option<RegData>> {
    match key.get_raw_value(name) {
        Ok(raw) => Ok(Some(RegData::from_value(raw))),
        Err(error) if is_not_found(&error) => Ok(None),
        Err(error) => Err(error),
    }
}

/// `RegistryKey.DeleteSubKey(name, throwOnMissingSubKey: false)`.
pub fn delete_subkey_ignore_missing(root: &RegKey, path: &str) -> io::Result<()> {
    match root.delete_subkey(path) {
        Ok(()) => Ok(()),
        Err(error) if is_not_found(&error) => Ok(()),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::borrow::Cow;
    use winreg::enums::RegType;

    fn raw(vtype: RegType, bytes: Vec<u8>) -> RegValue<'static> {
        RegValue {
            bytes: Cow::Owned(bytes),
            vtype,
        }
    }

    #[test]
    fn converts_dword_as_signed_int() {
        let data = RegData::from_value(raw(REG_DWORD, vec![0xFF, 0xFF, 0xFF, 0xFF]));
        assert_eq!(data, RegData::Int(-1));
        assert_eq!(data.to_dotnet_string(), "-1");
    }

    #[test]
    fn converts_sz_and_trims_trailing_nul() {
        let mut bytes = Vec::new();
        for unit in "506\0".encode_utf16() {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        let data = RegData::from_value(raw(REG_SZ, bytes));
        assert_eq!(data, RegData::String("506".to_string()));
        assert_eq!(data.as_cast_int(), None);
    }
}
