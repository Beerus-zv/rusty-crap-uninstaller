//! Port of `Klocman.IO.SysRestore` (C# `IO/SysRestore.cs`).

use crate::native::wmi::query;

/// C# `SysRestore.RestoreType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum RestoreType {
    ApplicationInstall = 0,
    ApplicationUninstall = 1,
    ModifySettings = 12,
    CancelledOperation = 13,
    Restore = 6,
    Checkpoint = 7,
    DeviceDriverInstall = 10,
    FirstRun = 11,
    BackupRecovery = 14,
}

const BEGIN_SYSTEM_CHANGE: i32 = 100;
const END_SYSTEM_CHANGE: i32 = 101;
const MAX_DESC_W: usize = 256;

fn log_error(message: &str, detail: Option<&str>) {
    match detail {
        Some(d) => println!("{message}: {d}"),
        None => println!("{message}"),
    }
}

/// Result of `StartRestore` — `(return status, sequence number)`; status is
/// `-1` when system restore is unavailable or the call failed.
pub fn start_restore(description: Option<&str>, creation_frequency: i32) -> (i32, i64) {
    let Some(description) = description else {
        // C# throws ArgumentNullException(nameof(strDescription)).
        panic!("ArgumentNullException: strDescription");
    };
    if !sys_restore_available() {
        return (-1, 0);
    }
    if creation_frequency >= 0 {
        if let Err(e) = set_creation_frequency(creation_frequency) {
            log_error("Failed to set SystemRestorePointCreationFrequency", Some(&e));
        }
    }
    let truncated: String = description.chars().take(MAX_DESC_W).collect();
    call_sr_set_restore_point(
        BEGIN_SYSTEM_CHANGE,
        RestoreType::ApplicationUninstall as i32,
        0,
        &truncated,
    )
}

/// `SysRestore.EndRestore`.
pub fn end_restore(seq: i64) -> i32 {
    end_or_cancel_restore(seq, RestoreType::ApplicationUninstall)
}

/// `SysRestore.CancelRestore`.
pub fn cancel_restore(seq: i64) -> i32 {
    end_or_cancel_restore(seq, RestoreType::CancelledOperation)
}

fn end_or_cancel_restore(seq: i64, restore_type: RestoreType) -> i32 {
    if !sys_restore_available() {
        return -1;
    }
    let (status, _) = call_sr_set_restore_point(END_SYSTEM_CHANGE, restore_type as i32, seq, "");
    status
}

/// `SysRestore.SysRestoreAvailable` — enumerates `root\default` `SystemRestore`.
pub fn sys_restore_available() -> bool {
    match query("ROOT\\DEFAULT", "SELECT * FROM SystemRestore", &[]) {
        Ok(rows) => !rows.is_empty(),
        Err(e) => {
            log_error("System Restore check failed", Some(&e));
            false
        }
    }
}

fn set_creation_frequency(minutes: i32) -> Result<(), String> {
    use winreg::enums::*;
    let hklm = winreg::RegKey::predef(HKEY_LOCAL_MACHINE);
    let key = hklm
        .open_subkey_with_flags(
            r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\SystemRestore",
            KEY_SET_VALUE,
        )
        .map_err(|e| e.to_string())?;
    let minutes = minutes as u32;
    key.set_value("SystemRestorePointCreationFrequency", &minutes)
        .map_err(|e| e.to_string())
}

/// Calls `SRSetRestorePointW`, returning `(nStatus, llSequenceNumber)`.
/// On failure the status is `-1` and the error is logged.
#[cfg(windows)]
fn call_sr_set_restore_point(event_type: i32, restore_type: i32, seq: i64, description: &str) -> (i32, i64) {
    use windows::Win32::System::Restore::{
        RESTOREPOINTINFOW, RESTOREPOINTINFO_EVENT_TYPE, RESTOREPOINTINFO_TYPE, SRSetRestorePointW,
        STATEMGRSTATUS,
    };
    let mut info = RESTOREPOINTINFOW {
        dwEventType: RESTOREPOINTINFO_EVENT_TYPE(event_type as u32),
        dwRestorePtType: RESTOREPOINTINFO_TYPE(restore_type as u32),
        llSequenceNumber: seq,
        szDescription: [0u16; 256],
    };
    for (i, c) in description.encode_utf16().take(MAX_DESC_W).enumerate() {
        info.szDescription[i] = c;
    }
    let mut status = STATEMGRSTATUS::default();
    // SAFETY: info is a valid RESTOREPOINTINFOW with a NUL-terminated
    // description (buffer is zeroed); status is a valid out struct.
    let ok = unsafe { SRSetRestorePointW(&info, &mut status) };
    if ok.as_bool() {
        (status.nStatus.0 as i32, status.llSequenceNumber)
    } else {
        let err = std::io::Error::last_os_error();
        log_error(
            "SRSetRestorePointW failed",
            Some(&format!("error code: {}", err.raw_os_error().unwrap_or(-1))),
        );
        (-1, 0)
    }
}

#[cfg(not(windows))]
fn call_sr_set_restore_point(_event_type: i32, _restore_type: i32, _seq: i64, _description: &str) -> (i32, i64) {
    (-1, 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn availability_does_not_panic() {
        let _ = sys_restore_available();
    }
}
