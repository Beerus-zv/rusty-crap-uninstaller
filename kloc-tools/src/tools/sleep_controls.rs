//! Port of `Klocman.Tools.SleepControls` (C# `Tools/SleepControls.cs`).

/// `SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED)` then
/// `ShutdownBlockReasonCreate(window_handle, block_reason)`.
/// Returns false on failure (matching the C# catch returning false).
pub fn prevent_sleep_or_shutdown(window_handle: isize, block_reason: &str) -> bool {
    #[cfg(windows)]
    {
        use windows::core::HSTRING;
        use windows::Win32::Foundation::HWND;
        use windows::Win32::System::Power::{SetThreadExecutionState, ES_CONTINUOUS, ES_SYSTEM_REQUIRED};
        use windows::Win32::System::Shutdown::ShutdownBlockReasonCreate;
        // SAFETY: HWND is a caller-supplied raw handle value; the reason is a
        // NUL-terminated HSTRING for the duration of the call.
        unsafe {
            let _ = SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED);
            let reason = HSTRING::from(block_reason);
            ShutdownBlockReasonCreate(HWND(window_handle as *mut core::ffi::c_void), &reason).is_ok()
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (window_handle, block_reason);
        false
    }
}

/// `SetThreadExecutionState(ES_CONTINUOUS)` then `ShutdownBlockReasonDestroy`.
pub fn allow_sleep_or_shutdown(window_handle: isize) -> bool {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::System::Power::{SetThreadExecutionState, ES_CONTINUOUS};
        use windows::Win32::System::Shutdown::ShutdownBlockReasonDestroy;
        // SAFETY: HWND is a caller-supplied raw handle value.
        unsafe {
            let _ = SetThreadExecutionState(ES_CONTINUOUS);
            ShutdownBlockReasonDestroy(HWND(window_handle as *mut core::ffi::c_void)).is_ok()
        }
    }
    #[cfg(not(windows))]
    {
        let _ = window_handle;
        false
    }
}

/// `SleepControls.PutToSleep`: `Application.SetSuspendState(Suspend, true, true)`
/// or `Hibernate`.
pub fn put_to_sleep() -> bool {
    #[cfg(windows)]
    {
        use windows::Win32::System::Power::SetSuspendState;
        // SAFETY: thin syscall wrapper, no pointers.
        unsafe { SetSuspendState(0, 1, 1) != 0 || SetSuspendState(1, 1, 1) != 0 }
    }
    #[cfg(not(windows))]
    {
        false
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn invalid_window_handle_returns_false_or_ok() {
        // Passing a null window handle makes ShutdownBlockReasonCreate fail;
        // the wrapper must report false rather than panic.
        assert!(!super::prevent_sleep_or_shutdown(0, "test"));
        assert!(!super::allow_sleep_or_shutdown(0));
    }
}
