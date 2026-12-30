//! Port of `Klocman.Extensions.ParentProcessUtilities` (C# `ParentProcessUtilities.cs`).
//!
//! Uses `NtQueryInformationProcess` with `ProcessBasicInformation` (class 0)
//! to read `InheritedFromUniqueProcessId`.

use std::io;

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct ProcessBasicInformation {
    reserved1: usize,
    peb_base_address: usize,
    reserved2_0: usize,
    reserved2_1: usize,
    unique_process_id: usize,
    inherited_from_unique_process_id: usize,
}

#[cfg(windows)]
mod imp {
    use super::ProcessBasicInformation;
    use std::io;

    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn NtQueryInformationProcess(
            process_handle: *mut core::ffi::c_void,
            process_information_class: u32,
            process_information: *mut core::ffi::c_void,
            process_information_length: u32,
            return_length: *mut u32,
        ) -> i32;
    }

    pub fn parent_pid_of_handle(handle: *mut core::ffi::c_void) -> io::Result<u32> {
        let mut pbi = ProcessBasicInformation::default();
        let mut ret_len: u32 = 0;
        // SAFETY: handle is a valid process handle passed by the caller (or
        // GetCurrentProcess pseudo-handle); pbi is a correctly-sized out buffer.
        let status = unsafe {
            NtQueryInformationProcess(
                handle,
                0,
                &mut pbi as *mut _ as *mut core::ffi::c_void,
                std::mem::size_of::<ProcessBasicInformation>() as u32,
                &mut ret_len,
            )
        };
        if status != 0 {
            return Err(io::Error::from_raw_os_error(status));
        }
        Ok(pbi.inherited_from_unique_process_id as u32)
    }
}

/// Return the parent PID of the current process.
#[cfg(windows)]
pub fn get_parent_process_id() -> io::Result<u32> {
    // GetCurrentProcess returns the pseudo-handle (-1 as HANDLE).
    let handle = -1isize as *mut core::ffi::c_void;
    imp::parent_pid_of_handle(handle)
}

/// Not available off-Windows.
#[cfg(not(windows))]
pub fn get_parent_process_id() -> io::Result<u32> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "ParentProcessUtilities requires Windows",
    ))
}

#[cfg(test)]
mod tests {
    #[test]
    #[cfg(windows)]
    fn current_process_has_parent_pid() {
        // A live process always has a parent (or 0 for Idle); must not error.
        // INFALLIBLE: live process always has readable ProcessBasicInformation.
        let pid = super::get_parent_process_id().unwrap();
        assert!(pid != u32::MAX);
    }
}
