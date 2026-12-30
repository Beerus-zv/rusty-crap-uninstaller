//! Minimal `System.ServiceProcess.ServiceController` port covering what
//! `OculusManager.RestartOculusService` uses: `Status`, `Stop`, `Start`,
//! `WaitForStatus(status, timeout)` for a local service.

use std::time::{Duration, Instant};

use helper_tools::get_system_message;
use helper_tools::result_win32::ResultWin32;
use windows::Win32::System::Services::{
    CloseServiceHandle, ControlService, OpenSCManagerW, OpenServiceW, QueryServiceStatusEx,
    SC_HANDLE, SC_MANAGER_CONNECT, SC_STATUS_PROCESS_INFO, SERVICE_CONTINUE_PENDING,
    SERVICE_CONTROL_STOP, SERVICE_PAUSED, SERVICE_PAUSE_PENDING, SERVICE_QUERY_STATUS,
    SERVICE_RUNNING, SERVICE_START, SERVICE_START_PENDING, SERVICE_STATUS,
    SERVICE_STATUS_PROCESS, SERVICE_STOP, SERVICE_STOPPED, SERVICE_STOP_PENDING,
    StartServiceW,
};
use windows::core::PCWSTR;

const ERROR_SERVICE_DOES_NOT_EXIST_CODE: u32 = 1060;
const ERROR_SERVICE_NOT_ACTIVE_CODE: u32 = 1062;
const ERROR_SERVICE_ALREADY_RUNNING_CODE: u32 = 1056;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceError(pub String);

impl std::fmt::Display for ServiceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServiceState {
    Stopped,
    StartPending,
    StopPending,
    Running,
    ContinuePending,
    PausePending,
    Paused,
    Unknown(u32),
}

fn win32_code(error: &windows::core::Error) -> u32 {
    let hr = error.code().0 as u32;
    if (hr & 0xFFFF_0000) == 0x8007_0000 {
        hr & 0xFFFF
    } else {
        hr
    }
}

fn win32_exception_message(error: &windows::core::Error) -> ServiceError {
    let code = win32_code(error);
    let message = get_system_message(ResultWin32(code as i32))
        .unwrap_or_else(|| format!("Unknown error (0x{code:08X})"));
    ServiceError(message)
}

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

/// A local `ServiceController`.
pub struct ServiceController {
    service_name: String,
}

impl ServiceController {
    pub fn new(service_name: &str) -> Self {
        Self {
            service_name: service_name.to_string(),
        }
    }

    unsafe fn open_scm(&self) -> Result<SC_HANDLE, ServiceError> {
        // SAFETY: null machine/database names select the local SCM; handle is closed by callers.
        match unsafe { OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), SC_MANAGER_CONNECT) } {
            Ok(handle) => Ok(handle),
            Err(_) => Err(ServiceError(
                "Cannot open Service Control Manager on computer '.'. This operation might require other privileges."
                    .to_string(),
            )),
        }
    }

    unsafe fn open_service(
        &self,
        scm: SC_HANDLE,
        access: u32,
    ) -> Result<SC_HANDLE, ServiceError> {
        let name = wide(&self.service_name);
        // SAFETY: `name` is NUL-terminated and outlives this call.
        match unsafe { OpenServiceW(scm, PCWSTR(name.as_ptr()), access) } {
            Ok(handle) => Ok(handle),
            Err(error) => {
                if win32_code(&error) == ERROR_SERVICE_DOES_NOT_EXIST_CODE {
                    Err(ServiceError(format!(
                        "Service {} was not found on computer '.'.",
                        self.service_name
                    )))
                } else {
                    Err(ServiceError(format!(
                        "Cannot open {} service on computer '.'.",
                        self.service_name
                    )))
                }
            }
        }
    }

    pub fn status(&self) -> Result<ServiceState, ServiceError> {
        // SAFETY: handles are closed on every path; the output buffer is sized
        // to SERVICE_STATUS_PROCESS as required by SC_STATUS_PROCESS_INFO.
        unsafe {
            let scm = self.open_scm()?;
            let service = match self.open_service(scm, SERVICE_QUERY_STATUS) {
                Ok(handle) => handle,
                Err(error) => {
                    let _ = CloseServiceHandle(scm);
                    return Err(error);
                }
            };
            let mut status = SERVICE_STATUS_PROCESS::default();
            let mut needed = 0u32;
            let buffer = std::slice::from_raw_parts_mut(
                (&mut status as *mut SERVICE_STATUS_PROCESS).cast::<u8>(),
                size_of::<SERVICE_STATUS_PROCESS>(),
            );
            let result =
                QueryServiceStatusEx(service, SC_STATUS_PROCESS_INFO, Some(buffer), &mut needed);
            let _ = CloseServiceHandle(service);
            let _ = CloseServiceHandle(scm);
            result.map_err(|error| win32_exception_message(&error))?;

            let state = status.dwCurrentState;
            Ok(if state == SERVICE_STOPPED {
                ServiceState::Stopped
            } else if state == SERVICE_START_PENDING {
                ServiceState::StartPending
            } else if state == SERVICE_STOP_PENDING {
                ServiceState::StopPending
            } else if state == SERVICE_RUNNING {
                ServiceState::Running
            } else if state == SERVICE_CONTINUE_PENDING {
                ServiceState::ContinuePending
            } else if state == SERVICE_PAUSE_PENDING {
                ServiceState::PausePending
            } else if state == SERVICE_PAUSED {
                ServiceState::Paused
            } else {
                ServiceState::Unknown(state.0)
            })
        }
    }

    pub fn stop(&self) -> Result<(), ServiceError> {
        // SAFETY: handles are closed on every path; status is a valid out pointer.
        unsafe {
            let scm = self.open_scm()?;
            let service = match self.open_service(scm, SERVICE_STOP | SERVICE_QUERY_STATUS) {
                Ok(handle) => handle,
                Err(error) => {
                    let _ = CloseServiceHandle(scm);
                    return Err(error);
                }
            };
            let mut status = SERVICE_STATUS::default();
            let result = ControlService(service, SERVICE_CONTROL_STOP, &mut status);
            let _ = CloseServiceHandle(service);
            let _ = CloseServiceHandle(scm);
            match result {
                Ok(()) => Ok(()),
                Err(error) if win32_code(&error) == ERROR_SERVICE_NOT_ACTIVE_CODE => {
                    Err(ServiceError(format!(
                        "Service {} cannot be stopped at this time.",
                        self.service_name
                    )))
                }
                Err(error) => Err(win32_exception_message(&error)),
            }
        }
    }

    pub fn start(&self) -> Result<(), ServiceError> {
        // SAFETY: handles are closed on every path; no service arguments are passed.
        unsafe {
            let scm = self.open_scm()?;
            let service = match self.open_service(scm, SERVICE_START | SERVICE_QUERY_STATUS) {
                Ok(handle) => handle,
                Err(error) => {
                    let _ = CloseServiceHandle(scm);
                    return Err(error);
                }
            };
            let result = StartServiceW(service, None);
            let _ = CloseServiceHandle(service);
            let _ = CloseServiceHandle(scm);
            match result {
                Ok(()) => Ok(()),
                Err(error) if win32_code(&error) == ERROR_SERVICE_ALREADY_RUNNING_CODE => {
                    Err(ServiceError(format!(
                        "Cannot start service {} on computer '.'.",
                        self.service_name
                    )))
                }
                Err(error) => Err(win32_exception_message(&error)),
            }
        }
    }

    pub fn wait_for_status(
        &self,
        desired: ServiceState,
        timeout: Duration,
    ) -> Result<(), ServiceError> {
        let start = Instant::now();
        loop {
            if self.status()? == desired {
                return Ok(());
            }
            if start.elapsed() >= timeout {
                return Err(ServiceError(
                    "Time out has expired and the operation has not been completed.".to_string(),
                ));
            }
            std::thread::sleep(Duration::from_millis(250));
        }
    }
}
