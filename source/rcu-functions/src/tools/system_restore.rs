//! Port of `Functions/Tools/SystemRestore.cs`.

use std::sync::atomic::{AtomicI64, Ordering};

use kloc_tools::io::sys_restore;

/// Currently running system restore sequence id (`long.MinValue` = none).
static CURRENT_RESTORE_ID: AtomicI64 = AtomicI64::new(i64::MIN);

/// `SystemRestore.BeginSysRestore`: starts a restore point when available.
/// Returns `false` when restore isn't available, the user cancelled, or
/// starting failed and the caller's continuation prompt was declined.
pub fn begin_sys_restore(
    count: i32,
    display_message: bool,
    confirm: impl FnOnce() -> bool,
    on_error_continue: impl FnOnce(&str) -> bool,
) -> bool {
    if !sys_restore::sys_restore_available() {
        return false;
    }
    if CURRENT_RESTORE_ID.load(Ordering::SeqCst) != i64::MIN {
        return true;
    }
    if display_message && !confirm() {
        return false;
    }
    end_sys_restore();
    let result = sys_restore::start_restore(
        Some(&get_system_restore_description(count)),
        3,
    );
    if result.0 < 0 {
        return on_error_continue("SysRestoreGenericError");
    }
    CURRENT_RESTORE_ID.store(result.1, Ordering::SeqCst);
    true
}

/// `SystemRestore.CancelSysRestore`.
pub fn cancel_sys_restore() {
    let id = CURRENT_RESTORE_ID.swap(i64::MIN, Ordering::SeqCst);
    if id != i64::MIN {
        let _ = sys_restore::cancel_restore(id);
    }
}

/// `SystemRestore.EndSysRestore`.
pub fn end_sys_restore() {
    let id = CURRENT_RESTORE_ID.swap(i64::MIN, Ordering::SeqCst);
    if id != i64::MIN {
        let _ = sys_restore::end_restore(id);
    }
}

/// `MessageBoxes.GetSystemRestoreDescription`. The en-US string is
/// `"Created before uninstalling {0} application(s) using Rusty Crap Uninstaller"`.
pub fn get_system_restore_description(count: i32) -> String {
    format!(
        "Created before uninstalling {count} application(s) using Rusty Crap Uninstaller"
    )
}
