# `windows` crate 0.101.0 — BCUninstaller C#→Rust port research

Crate: `windows = "0.101"` (crates.io, published 2026-11-30; edition 2024, rust-version 1.85).
Deps: `windows-core`, `windows-collections`, `windows-future`, `windows-numerics`, `windows-reference`, `windows-time` (all 0.101.0); `default-features = false`; `#![cfg(windows)]`.
Crate layout: `windows/src/lib.rs` does `pub use windows_core as core;` then `include!("Windows/mod.rs")`. **`windows::core`** is the public re-export path (do not depend on `windows-core` directly unless needed).
Every API is `pub unsafe fn` unless it is a COM/WinRT method on a wrapper struct, or a constant. Generated module paths mirror namespaces: `windows::Win32::System::Registry`, `windows::Management::Deployment`, etc.
Docs: <https://docs.rs/windows/0.101.0/windows/> (mostly re-exports; signatures live at <https://microsoft.github.io/windows-docs-rs/> and in the crate source).

## Cargo features (opt-in per namespace, tree-expanded)

Feature flags enable the namespace and every ancestor. Verified from `Cargo.toml`:

| Feature | Pulls in | Gives |
|---|---|---|
| `Win32_Foundation` | `Win32` | `HANDLE`, `HWND`, `HKEY`, `WIN32_ERROR`, `WAIT_EVENT`, `CloseHandle`, `GetLastError`, `LocalFree`, `ERROR_*` |
| `Win32_System_Registry` | `Win32_System` | `Reg*` |
| `Win32_System_Services` | `Win32_System` | `OpenSCManagerW` … |
| `Win32_System_TaskScheduler` | `Win32_System` | `ITaskService`, `TaskScheduler` CLSID, `ITaskFolder` … |
| `Win32_System_Com` (+ `_StructuredStorage`, `_Events`, `_UI`) | `Win32_System` | `CoInitializeEx`, `CoCreateInstance`, `CoTaskMemFree`, `VARIANT` helpers via `Variant` |
| `Win32_System_Wmi` | `Win32_System` | `IWbemLocator`, `IWbemServices`, `WbemLocator` CLSID |
| `Win32_System_Com` + `Win32_System_Wmi` | | WMI COM |
| `Win32_System_Variant` | `Win32_System` | `VARIANT`, `VariantInit()`, `VariantClear()` |
| `Win32_System_Threading` | `Win32_System` | `CreateProcessW`, `WaitForSingleObject`, `GetExitCodeProcess`, `CreateMutexW`, `CreateEventW`, `CreateJobObjectW`? (jobs are separate), `OpenProcessToken`, `CreateToolhelp32Snapshot`? (ToolHelp) |
| `Win32_System_JobObjects` | `Win32_System` | `CreateJobObjectW`, `AssignProcessToJobObject`, `SetInformationJobObject`, `TerminateJobObject` |
| `Win32_System_ProcessStatus` | `Win32_System` | `EnumProcesses`, `K32EnumProcesses`, `K32GetModuleBaseNameW`, `K32GetProcessImageFileNameW` |
| `Win32_System_Diagnostics_ToolHelp` | `Win32_System_Diagnostics` | `CreateToolhelp32Snapshot`, `Process32FirstW/NextW`, `Module32FirstW/NextW` |
| `Win32_System_Pipes` | `Win32_System` | `CreatePipe`, `CreateNamedPipeW`, `ConnectNamedPipe`, `WaitNamedPipeW`, `PeekNamedPipe`, `TransactNamedPipe` |
| `Win32_System_ApplicationInstallationAndServicing` | `Win32_System` | `Msi*` |
| `Win32_System_Environment` | `Win32_System` | `ExpandEnvironmentStringsW`, `GetEnvironmentVariableW`, `GetCommandLineW`, `FreeEnvironmentStringsW` |
| `Win32_System_SystemInformation` | `Win32_System` | `GetSystemInfo`, `GetNativeSystemInfo`, `GetWindowsDirectoryW`, `GetComputerNameExW` |
| `Win32_System_LibraryLoader` | `Win32_System` | `LoadLibraryW`, `GetProcAddress`, `FreeLibrary` |
| `Win32_System_Console` | `Win32_System` | `SetConsoleOutputCP`, `WriteConsoleW`, `GetStdHandle`, `AllocConsole`, `AttachConsole`, `SetConsoleMode` |
| `Win32_Storage_FileSystem` | `Win32_Storage` | `CreateFileW`, `ReadFile`, `WriteFile`, `FindFirstFileW`, `DeleteFileW`, `MoveFileExW`, `CopyFileW` |
| `Win32_Graphics_Gdi` | `Win32_Graphics` | `CreateCompatibleDC`, `CreateCompatibleBitmap`, `GetDIBits`, `DeleteObject`, `DeleteDC`, `GetObjectW` |
| `Win32_UI_Shell` (+ `Win32_UI_Shell_Common`, `_PropertiesSystem`) | `Win32_UI` | `ShellExecuteExW`, `SHGetKnownFolderPath`, `SHGetFileInfoW`, `ExtractIconExW`, `IsUserAnAdmin`, `FOLDERID_*` |
| `Win32_UI_WindowsAndMessaging` | `Win32_UI` | `HICON`, `GetIconInfo`, `DestroyIcon`, `LoadIconW`, `RegisterClassExW`, `CreateWindowExW`, `GetMessageW`, `PostMessageW`, `SetWindowsHookExW` |
| `Win32_Security` / `Win32_Security_Authorization` | `Win32` | `GetTokenInformation`, `CheckTokenMembership`, `ConvertSidToStringSidW`, `AllocateAndInitializeSid` etc. |
| `Management_Deployment` → `Management` | `Management` | WinRT `PackageManager` |
| `ApplicationModel` | `Foundation` | WinRT `Package` |
| `Foundation`, `Foundation_Collections` | | WinRT `Uri`, `PropertyValue`, `IIterable` |

Feature names are exact case; wrong name = compile error listing available features.

## 1. Core types (`windows::core::*`)

`windows::core` re-exports `windows_result::*` and `windows_strings::*` plus `GUID`, `IUnknown`, `Interface`, `Param`, `Free`, `Owned`, `HRESULT`, `Result`, `BOOL`, `PCWSTR`, `PWSTR`, `HSTRING`, `BSTR`, `w!`.

| Type | Shape / construction | Notes |
|---|---|---|
| `PCWSTR` | `PCWSTR(*const u16)`; `w!("text")` yields `PCWSTR`; `PCWSTR::null()`; `HSTRING::as_ptr()` | NUL-terminated UTF-16. Literal via `windows::core::w!`. |
| `PWSTR` | `PWSTR(*mut u16)`; `PWSTR::null()`; `.as_ptr()` | Mutable out-buffer; wrap `Vec<u16>` (`buf.as_mut_ptr()`) and pass length separately; convert via `PWSTR::to_string()` (lossy) after the call. |
| `HSTRING` | UTF-16 RAII string; `HSTRING::from("x")`; `hstr.to_string_lossy()` / `Display` | Owns its buffer. Used by WinRT APIs and `Param<PCWSTR>` (so `&HSTRING` works where `PCWSTR` expected). |
| `BSTR` | Length-prefixed UTF-16 RAII; `BSTR::from("x")`, `Deref<Target=[u16]>` | COM `BSTR` params. |
| `BOOL` | `BOOL(i32)`; `as_bool()`; `true.into()` | Win32 BOOL (`i32`), not Rust `bool`. |
| `HRESULT` | `HRESULT(i32)`; `hr.ok()?` → `Result<()>`; `hr.is_ok()`, `hr.is_err()`; `S_FALSE` is success | Returned *bare* by `CoInitializeEx`, `CoInitialize`. |
| `GUID` | `GUID::from_u128(0x...)`; `GUID::from_u128(0x0f87369f_a4e5_4cfc_bd3e_73e6154572dd)` | `CLSID_*` are `pub const … : GUID`. |
| `Result<T>` | `windows::core::Result<T> = std::result::Result<T, Error>`; `Error` wraps `HRESULT` with `code()`, `message()` | Win32 APIs returning `Result<T>` convert `GetLastError()` → `HRESULT_FROM_WIN32`. |
| `w!` | `w!("C:\\path")` → `PCWSTR` | Not `L"…"` (Rust has no wide literals). |

`HANDLE` is `HANDLE(*mut c_void)` in `Win32::Foundation` with `.0`; ownership is manual — `CloseHandle(h)?`. `windows::core::Free` + `Owned<T>` exist (`resources.rs`) for wrapping, but Win32 `HANDLE` does not auto-close on `Drop`. `HWND`, `HKEY`, `SC_HANDLE`, `HICON`, `HBITMAP`, `HMODULE`, `HINSTANCE` are all distinct newtypes over `*mut c_void` (no implicit conversion).

## 2. Registry (`Win32_System_Registry`)

Returns `WIN32_ERROR` (`.0 == 0` for success), **not** `Result`. Open with `KEY_READ | KEY_WOW64_64KEY` / `KEY_WOW64_32KEY` to read the 64/32 views on Windows 11 (HKLM\Software\WOW6432Node).

```rust
use windows::Win32::System::Registry::*;
use windows::Win32::Foundation::*;
let mut hkey = HKEY::default();
let e = RegOpenKeyExW(HKEY_LOCAL_MACHINE, w!("SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall"),
    0, KEY_READ | REG_SAM_FLAGS(KEY_WOW64_64KEY.0), &mut hkey); // returns WIN32_ERROR
if e == ERROR_SUCCESS {
    let mut sub = HKEY::default();
    let _ = RegOpenKeyExW(hkey, w!("SomeApp"), None, KEY_READ, &mut sub);
    let mut len: u32 = 0;
    let _ = RegQueryValueExW(sub, w!("DisplayName"), None, None, None, Some(&mut len));
    let mut buf = vec![0u8; len as usize];
    let mut ty = REG_VALUE_TYPE::default();
    let _ = RegQueryValueExW(sub, w!("DisplayName"), None, Some(&mut ty), Some(buf.as_mut_ptr()), Some(&mut len));
    let _ = RegCloseKey(sub);
    let _ = RegCloseKey(hkey);
}
```

Signatures (selected, exact):
- `RegOpenKeyExW<P1: Param<PCWSTR>>(hkey: HKEY, lpsubkey: P1, uloptions: Option<u32>, samdesired: REG_SAM_FLAGS, phkresult: *mut HKEY) -> WIN32_ERROR`
- `RegEnumKeyExW(hkey, dwindex: u32, lpname: Option<PWSTR>, lpcchname: *mut u32, lpreserved: Option<*const u32>, lpclass: Option<PWSTR>, lpcchclass: Option<*mut u32>, lpftlastwritetime: Option<*mut FILETIME>) -> WIN32_ERROR`
- `RegEnumValueW(hkey, dwindex, lpvaluename: Option<PWSTR>, lpcchvaluename: *mut u32, lpreserved: Option<*const u32>, lptype: Option<*mut u32>, lpdata: Option<*mut u8>, lpcbdata: Option<*mut u32>) -> WIN32_ERROR`
- `RegQueryValueExW<P1>(hkey, lpvaluename: P1, lpreserved: Option<*const u32>, lptype: Option<*mut REG_VALUE_TYPE>, lpdata: Option<*mut u8>, lpcbdata: Option<*mut u32>) -> WIN32_ERROR`
- `RegSetValueExW<P1>(hkey, lpvaluename: P1, reserved: Option<u32>, dwtype: REG_VALUE_TYPE, lpdata: Option<&[u8]>) -> WIN32_ERROR`
- `RegGetValueW(hkey, lpsubkey, lpvalue, dwflags: REG_ROUTINE_FLAGS, pdwtype, pvdata, pcbdata) -> WIN32_ERROR`
- `RegDeleteTreeW(hkey, lpsubkey) -> WIN32_ERROR`, `RegDeleteKeyExW(hkey, lpsubkey, samdesired: u32, reserved: Option<u32>)`, `RegDeleteValueW(hkey, lpvaluename)`, `RegCloseKey(hkey) -> WIN32_ERROR`
- `RegQueryInfoKeyW(hkey, …) -> WIN32_ERROR` for counts / max lengths.
- Constants: `HKEY_LOCAL_MACHINE`, `HKEY_CURRENT_USER`, `HKEY_CLASSES_ROOT`, `KEY_READ`, `KEY_WRITE`, `KEY_ENUMERATE_SUB_KEYS`, `KEY_WOW64_64KEY`, `KEY_WOW64_32KEY`, `REG_SZ`, `REG_DWORD`, `REG_EXPAND_SZ`, `REG_BINARY`, `REG_MULTI_SZ`.
- Alternative: `winreg` crate (typed strings, `OpenKey`, `enum_values`, `get_value::<T>`); no extra features, but two string layers (`winreg` returns `String`, you convert to `HSTRING`/`PCWSTR`).

Traps: 64/32-bit view (`KEY_WOW64_*`); `LPCTSTR`/`REG_SZ` sizes in bytes **including** the UTF-16 NUL byte; `RegEnumValueW` two-call with `ERROR_MORE_DATA` (234); callers must close every non-predefined `HKEY`; `RegQueryValueExW` with `None`/`None` returns `ERROR_SUCCESS` + length.

## 3. Process launch, jobs, known folders (`Win32_UI_Shell`, `Win32_System_Threading`, `Win32_System_JobObjects`)

- `ShellExecuteExW(pExecInfo: *mut SHELLEXECUTEINFOW) -> Result<()>` — `SHELLEXECUTEINFOW { cbSize: size_of::<SHELLEXECUTEINFOW>() as u32, fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_FLAG_NO_UI, lpFile: w!("msiexec.exe"), lpParameters: w!("/x {GUID} /qn"), lpVerb: w!("runas"), nShow: SW_SHOWNORMAL, ..Default::default() }`. Elevation via `lpVerb = w!("runas")`; gets `hProcess` in `info.hProcess` when `SEE_MASK_NOCLOSEPROCESS` set → `WaitForSingleObject(info.hProcess, INFINITE)` + `GetExitCodeProcess` + `CloseHandle`.
- `CreateProcessW<P0, P7>(lpApplicationName: P0, lpCommandLine: Option<PWSTR> /* MUTABLE */, lpProcessAttributes: Option<*const SECURITY_ATTRIBUTES>, lpThreadAttributes: Option<*const SECURITY_ATTRIBUTES>, bInheritHandles: bool, dwCreationFlags: PROCESS_CREATION_FLAGS, lpEnvironment: Option<*const c_void>, lpCurrentDirectory: P7, lpStartupInfo: *const STARTUPINFOW, lpProcessInformation: *mut PROCESS_INFORMATION) -> Result<()>`. `lpCommandLine` must be a mutable `Vec<u16>` buffer (`PWSTR(buf.as_mut_ptr())`) — the API may modify it in place.
- `WaitForSingleObject(hHandle: HANDLE, dwMilliseconds: u32) -> WAIT_EVENT` (plain return, compare `WAIT_OBJECT_0` / `WAIT_TIMEOUT` / `WAIT_FAILED`).
- `GetExitCodeProcess(hProcess: HANDLE, lpExitCode: *mut u32) -> Result<()>`; `TerminateProcess(hProcess, uExitCode: u32) -> Result<()>`; `OpenProcess(dwDesiredAccess: PROCESS_ACCESS_RIGHTS, bInheritHandle: bool, dwProcessId: u32) -> Result<HANDLE>`.
- Jobs: `CreateJobObjectW(None, None) -> Result<HANDLE>`; `SetInformationJobObject(hjob, JobObjectExtendedLimitInformation, &info as *const _ as *const c_void, size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32) -> Result<()>` with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`; `AssignProcessToJobObject(hjob, hProcess) -> Result<()>`; `TerminateJobObject(hjob, 1) -> Result<()>`.
- `SHGetKnownFolderPath(rfid: *const GUID, dwFlags: KNOWN_FOLDER_FLAG, hToken: Option<HANDLE>) -> Result<PWSTR>` — result is `CoTaskMemFree(Some(pwstr.0 as *const _))` after `pwstr.to_string()`. `FOLDERID_*` GUID constants live in `Win32::UI::Shell` (e.g. `FOLDERID_ProgramFilesX64`, `FOLDERID_ProgramData`, `FOLDERID_LocalAppData`, `FOLDERID_RoamingAppData`, `FOLDERID_ProgramFiles`, `FOLDERID_System`).
- `CommandLineToArgvW(lpCmdLine: PCWSTR, pNumArgs: *mut i32) -> *mut PWSTR` → freed with `LocalFree(Some(HLOCAL(ptr as *mut c_void)))`.
- `SHGetFolderPathW` also present (`[u16;260]` out) but superseded by `SHGetKnownFolderPath`.

Traps: `SHELLEXECUTEINFOW.cbSize` must be set; `hProcess` may be null if `SEE_MASK_NOCLOSEPROCESS` absent; `CreateProcessW` command line buffer must stay alive and writable for the call; job objects: process must not already be in a job (Windows 7+ nested jobs OK, Win11 fine); `SHGetKnownFolderPath` memory is COM task allocator, **not** `LocalFree`/`HeapFree`.

## 4. MSI (`Win32_System_ApplicationInstallationAndServicing`)

All `Msi*` return `u32` error codes (`ERROR_SUCCESS == 0`), **never** `Result`. `MSIHANDLE` is `u32`, closed with `MsiCloseHandle(h) -> u32`; `MsiCloseAllHandles() -> u32`.

- `MsiEnumProductsExW<P0, P1>(szProductCode: P0, szUserSid: P1, dwContext: u32, dwIndex: u32, szInstalledProductCode: Option<&mut [u16; 39]>, pdwInstalledContext: Option<*mut MSIINSTALLCONTEXT>, szSid: Option<PWSTR>, pcchSid: Option<*mut u32>) -> u32`. Pass `None` for product/user SID, `dwContext = 0` for all, increment `dwIndex` until `ERROR_NO_MORE_ITEMS (259)`. Per-user + per-machine: `MSIINSTALLCONTEXT_USERUNMANAGED (2)`, `MSIINSTALLCONTEXT_USERMANAGED (1)`, `MSIINSTALLCONTEXT_MACHINE (4)`.
- `MsiGetProductInfoExW<P0, P1, P3>(szProductCode, szUserSid, dwContext: MSIINSTALLCONTEXT, szProperty: P3, szValue: Option<PWSTR>, pcchValue: Option<*mut u32>) -> u32` — two-call: first `None, Some(&mut len)` gets length (incl. NUL); allocate `Vec<u16>`; call again; `ERROR_MORE_DATA (234)` → grow and retry. Properties: `INSTALLPROPERTY_INSTALLEDPRODUCTNAME`, `INSTALLPROPERTY_VERSIONSTRING`, `INSTALLPROPERTY_PUBLISHER`, `INSTALLPROPERTY_INSTALLDATE`, `INSTALLPROPERTY_INSTALLLOCATION`, `INSTALLPROPERTY_UNINSTALLSTRING`, `INSTALLPROPERTY_PRODUCTICON`.
- `MsiQueryProductStateW(szProduct: PCWSTR) -> INSTALLSTATE` (`INSTALLSTATE_DEFAULT` = installed, `INSTALLSTATE_ABSENT`, `INSTALLSTATE_UNKNOWN`).
- `MsiEnumRelatedProductsW(lpUpgradeCode: PCWSTR, dwReserved: Option<u32>, iProductIndex: u32, lpProductBuf: PWSTR /* [u16;39] */) -> u32`.
- `MsiOpenDatabaseW<P0, P1>(szDatabasePath: P0, szPersist: P1, phDatabase: *mut MSIHANDLE) -> u32` (`MSIDBOPEN_READONLY`); `MsiDatabaseOpenViewW<P1>(hDatabase, szQuery: P1, phView: *mut MSIHANDLE)`; `MsiViewExecute(hView, hRecord)` (pass `MSIHANDLE(0)` for none); `MsiViewFetch(hView, &mut hRecord) -> u32` until `ERROR_NO_MORE_ITEMS`; `MsiRecordGetStringW(hRecord, iField, Option<PWSTR>, Option<*mut u32>) -> u32`; `MsiRecordGetInteger(hRecord, iField) -> i32` (`MSI_NULL_INTEGER = i32::MIN`); `MsiViewClose(hView)`; `MsiCloseHandle`.
- `MsiGetComponentPathW(szProduct, szComponent, lpPathBuf: Option<PWSTR>, pcchBuf: Option<*mut u32>) -> INSTALLSTATE`; `MsiEnumComponentsExW`, `MsiGetPatchInfoExW`, `MsiEnumPatchesExW`, `MsiGetTargetPathW`, `MsiGetUserInfoW` all present.

Traps: **string lifetimes** — all MSI strings are UTF-16, length in `u16` **chars including the NUL**; the two-call pattern returns `ERROR_MORE_DATA` (234) when buffer is short, never trust the first length blindly; `*W` functions only (no ANSI); `MSIHANDLE` must be closed (`MsiCloseAllHandles` last resort) or the calling thread leaks; `MsiEnumProductsExW` returns the product code in `szInstalledProductCode` (exact 39-char GUID buffer); `MsiRecordGetInteger` returns `i32`, not `u32`.

## 5. Services & Scheduled Tasks

**Services** (`Win32_System_Services`, all `Result`-returning):
- `OpenSCManagerW<P0, P1>(lpMachineName: P0, lpDatabaseName: P1, dwDesiredAccess: u32) -> Result<SC_HANDLE>` — `None, None, SC_MANAGER_ENUMERATE_SERVICE.0`.
- `EnumServicesStatusExW<P9>(hSCManager, InfoLevel: SC_ENUM_TYPE /* SC_ENUM_PROCESS_INFO */, dwServiceType: ENUM_SERVICE_TYPE, dwServiceState: ENUM_SERVICE_STATE, lpServices: Option<&mut [u8]>, pcbBytesNeeded: *mut u32, lpServicesReturned: *mut u32, lpResumeHandle: Option<*mut u32>, pszGroupName: P9) -> Result<()>`. Loop: call with `None` to get size (`ERROR_MORE_DATA`) → allocate `Vec<u8>` → re-call with resume handle until no more; cast buffer to `ENUM_SERVICE_STATUS_PROCESSW` slices (`lpServiceName`/`lpDisplayName` are `PWSTR` into the buffer, `ServiceStatusProcess.dwCurrentState`, `dwProcessId`).
- `OpenServiceW(hSCManager, lpServiceName: P1, dwDesiredAccess: u32) -> Result<SC_HANDLE>`; `QueryServiceStatusEx(hService, SC_STATUS_PROCESS_INFO, &mut buf, &mut needed) -> Result<()>`; `QueryServiceConfigW(hService, Option<*mut QUERY_SERVICE_CONFIGW>, cbBufSize, &mut needed) -> Result<()>`; `StartServiceW(hService, None) -> Result<()>`; `ControlService(hService, SERVICE_CONTROL_STOP.0, &mut status) -> Result<()>`; `DeleteService`; `ChangeServiceConfigW`; `CreateServiceW`.
- `CloseServiceHandle(SC_HANDLE) -> Result<()>` — same for `SC_HANDLE` from both functions. There is no auto-close on `SC_HANDLE` (raw newtype).

**Scheduled Tasks** (`Win32_System_TaskScheduler`) — full COM interface set generated, no `new()` factory:
- `CoCreateInstance::<_, ITaskService>(&TaskScheduler, None, CLSCTX_INPROC_SERVER)` (`TaskScheduler` is the CLSID const `0x0f87369f_a4e5_4cfc_bd3e_73e6154572dd`; `CLSID_CTaskScheduler` = legacy `ITaskScheduler`).
- `ITaskService::Connect(&self, serverName: &VARIANT, user: &VARIANT, domain: &VARIANT, password: &VARIANT) -> Result<()>` — pass empty `VARIANT::default()` (local machine, current user: `VARIANT::default()` fields are valid; `VariantInit()` also works).
- `ITaskService::GetFolder(&self, path: &BSTR) -> Result<ITaskFolder>` (`BSTR::from("\\")`); `GetRunningTasks(flags: i32) -> Result<IRunningTaskCollection>`; `Connected() -> Result<VARIANT_BOOL>`; `ConnectedUser() -> Result<BSTR>`.
- `ITaskFolder::GetTasks(flags) -> Result<IRegisteredTaskCollection>`, `GetTask(name: &BSTR) -> Result<IRegisteredTask>`, `GetFolders(flags)`, `RegisterTaskDefinition(...)`, `Delete(name)`.
- `IRegisteredTask::{Name, Path, State, Enabled, Definition, Run(&VARIANT), Stop, GetRunTimes}`; `IRunningTask::{InstanceGuid, Name, State, CurrentAction}`; `ITaskDefinition::{Triggers, Actions, Settings, RegistrationInfo}`.
- `ITaskService_Impl: Com::IDispatch_Impl` (vtable generated; callable from Rust directly via `windows::core::Interface`).

Traps: `CoInitializeEx` must run before `CoCreateInstance` (MTA or STA, both work for TaskScheduler; MTA for Services/WMI); all COM methods are `&self` and return `Result`; `ITaskService` needs features `Win32_System_TaskScheduler` + `Win32_System_Com` + `Win32_System_Variant` (for `VARIANT`); `BSTR`/`VARIANT` params are references (must outlive the call); `Connect` takes `&VARIANT` (not `Option`); the TaskScheduler CLSID constant is named `TaskScheduler`, while legacy `ITaskScheduler` uses `CLSID_CTaskScheduler`.

## 6. WMI (`Win32_System_Wmi` + `Win32_System_Com`)

`windows` ships the COM interfaces and class ID:
- `pub const WbemLocator: GUID` (`4590f811_1d3a_11d0_891f_00aa004b2e24`), interfaces `IWbemLocator`, `IWbemServices`, `IEnumWbemClassObject`, `IWbemClassObject`, `IWbemContext`, `IWbemObjectSink`.
- `let loc: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;`
- `loc.ConnectServer(&BSTR::from("ROOT\\CIMV2"), &BSTR::from(""), &BSTR::from(""), &BSTR::from(""), &BSTR::from(""), 0, None)?` — exact: `ConnectServer(&self, strNetworkResource: &BSTR, strUser: &BSTR, strPassword: &BSTR, strLocale: &BSTR, strAuthority: &BSTR, lSecurityFlags: i32, pCtx: P7 /* Option<&IWbemContext>, pass None */) -> Result<IWbemServices>`. (`ISWbemLocator`/`ISWbemServices` also generated — `Scripting.Dictionary`-style wrappers with `ExecQuery(&BSTR, &BSTR, i32, None) -> Result<ISWbemObjectSet>`.)
- `svc.ExecQuery(&BSTR::from("WQL"), &BSTR::from("SELECT * FROM Win32_Product"), WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY, None, &mut en)?` — exact on `IWbemServices`: `ExecQuery(&self, strQueryLanguage: &BSTR, strQuery: &BSTR, lFlags: WBEM_GENERIC_FLAG_TYPE, pCtx: P4, ppEnum: *mut Option<IEnumWbemClassObject>) -> Result<()>`. Iterate: `en.Next(WBEM_INFINITE.0 as i32, &mut objs, &mut ret)` returns `HRESULT` (check `WBEM_S_FALSE`/`ret`); `obj.Get(w!("Name"), 0, &mut var, None)` (`P0: Param<PCWSTR>`); read `var.Anonymous.Anonymous.vt` and `var.Anonymous.Anonymous.Anonymous.bstrVal`.
- Manual fallback: `windows` also has the *raw* COM helpers if you prefer `CoInitializeSecurity` + `CoSetProxyBlanket` (`Win32_System_Com`), and the WinRT-free Win32 `IEnumWbemClassObject` FFI is fully generated. The crate does *not* ship a higher-level `SELECT` wrapper; no `serde`/object mapper — you read `VARIANT` fields by hand.

Traps: call `CoInitializeEx(None, COINIT_MULTITHREADED)` first; `CoInitializeSecurity` once per process if you need proxy auth (otherwise WMI may return `WBEM_E_ACCESS_DENIED`); `IWbemClassObject::Get` allocates a `VARIANT` you must `VariantClear` (or `windows_core` `VARIANT` drop); `BSTR` params are `&BSTR`, not `PCWSTR`; query strings can be huge (WQL) — build `HSTRING` or `BSTR` from `String`.

## 7. WinRT / UWP (`Management_Deployment`, `ApplicationModel`, `Foundation`)

0.101 exposes WinRT types as root modules (`windows::Management::Deployment::PackageManager`, `windows::ApplicationModel::Package`, `windows::Foundation::Uri`, `windows::Foundation::Collections::*` re-exported from `windows-collections`, `windows::Foundation::IAsyncOperation`/`IAsyncOperationWithProgress` from `windows-future`). Activation factory constructors are generated:
- `let pm = PackageManager::new()?;` (`pub fn new() -> Result<Self>`).
- `pm.FindPackages() -> Result<IIterable<Package>>`; `FindPackagesByUserSecurityId(&HSTRING) -> Result<IIterable<Package>>`; `FindPackagesByNamePublisher(&HSTRING, &HSTRING) -> Result<IIterable<Package>>`; `FindPackageByPackageFullName(&HSTRING) -> Result<Package>`; `FindPackagesByPackageFamilyName(&HSTRING) -> Result<IIterable<Package>>`; `FindPackagesWithPackageTypes(PackageTypes) -> Result<IIterable<Package>>`.
- Iteration: `let it = iterable.First()?;` then `while it.HasCurrent()? { let p = it.Current()?; ...; it.MoveNext()?; }`. `windows::Foundation::Collections` **re-exports** `IIterable`, `IIterator`, `IVectorView`, `IMap`, `IKeyValuePair` from the `windows-collections` crate (same type identity: `windows_collections::IIterable<Package>`), and `windows::Foundation` re-exports `IAsyncOperation`/`IAsyncOperationWithProgress` from `windows-future`. `Package::{Id() -> Result<PackageId>, DisplayName(), Publisher(), InstalledLocation(), IsBundle(), GetAppInstallerInfo()}`; `PackageId::{Name(), Version(), FullName(), FamilyName(), Publisher()}`.
- Removal: `pm.RemovePackageAsync(&HSTRING) -> Result<IAsyncOperationWithProgress<DeploymentResult, DeploymentProgress>>` — await via `windows_future::IAsyncOperation::get()` (blocking) or `.await` (needs `windows-future` `IntoFuture`/executor feature). `RemovePackageWithOptionsAsync`, `RemovePackageByUriAsync`, `DeprovisionPackageForAllUsersAsync`, `AddPackageAsync`, `CleanupForUserAsync` likewise.
- `windows::Foundation::Uri::CreateUri(&HSTRING)?`; `PropertyValue::CreateString`, `CreateUInt32`, etc.
- WinRT activation: generated classes with a `new()` call the WinRT activation factory internally (`windows::core::factory::<C, I>()`); for raw activation use `RoActivateInstance` (`Win32_System_WinRT`), `RoGetActivationFactory` (`Win32_System_WinRT` feature — add explicitly).

Traps: WinRT strings are `HSTRING`/`&HSTRING`; `IIterable`/`IAsyncOperation` types live in `windows-collections`/`windows-future` crates and are **re-exported** as `windows::Foundation::Collections::IIterable` and `windows::Foundation::IAsyncOperation` (import those). `Package` is a WinRT runtime class; `PackageManager` requires Windows 10+ and may fail on server/LTSC without `Management_Deployment` (AppX) available → handle `Err` (HRESULT). Async calls return `IAsyncOperation` — you must either block (`join()`/`.get()`) or run under a WinRT apartment; no blocking on STA UI thread. WinRT types require `windows` feature `Foundation` (and `Management_Deployment` pulls `Management` but not `Foundation` — add `Foundation` manually for `IAsyncOperation`/`Uri`).

## 8. Icons / GDI (`Win32_UI_Shell`, `Win32_UI_WindowsAndMessaging`, `Win32_Graphics_Gdi`)

- `SHGetFileInfoW<P0>(pszPath: P0, dwFileAttributes: FILE_FLAGS_AND_ATTRIBUTES, psfi: Option<*mut SHFILEINFOW>, cbFileInfo: u32, uFlags: SHGFI_FLAGS) -> usize` — `uFlags = SHGFI_ICON | SHGFI_LARGEICON` (or `SHGFI_SMALLICON`, `SHGFI_USEFILEATTRIBUTES`, `SHGFI_DISPLAYNAME`, `SHGFI_TYPENAME`); result nonzero → `SHFILEINFOW.hIcon` (`HICON`), `iIcon` (index). Caller owns `hIcon`: `DestroyIcon(hIcon)?`.
- `ExtractIconExW<P0>(lpszFile: P0, nIconIndex: i32, phiconLarge: Option<*mut HICON>, phiconSmall: Option<*mut HICON>, nIcons: u32) -> u32` — returns the number of icons extracted (pass `nIcons = 1`); negative `nIconIndex` = extract by resource ID; caller `DestroyIcon`s.
- `SHGetStockIconInfo(siid: SHSTOCKICONID, uFlags: SHGSI_FLAGS, psii: *mut SHSTOCKICONINFO) -> Result<()>` (set `cbSize`, `SHGSI_ICON | SHGSI_LARGEICON`).
- `GetIconInfo(hIcon: HICON, pIconInfo: *mut ICONINFO) -> Result<()>` — fills `hbmMask`, `hbmColor` (HBITMAPs), `fIcon`, `xHotspot`, `yHotspot`. **Caller owns the two bitmaps** → `DeleteObject(hbm as HGDIOBJ)?`.
- `CreateIconFromResourceEx(presbits: &[u8], fIcon: bool, dwVer: u32, cxDesired: i32, cyDesired: i32, flags: IMAGE_FLAGS) -> Result<HICON>` — from a `.ico`/PE resource byte slice (`fIcon = true`, `dwVer = 0x00030000`); `LoadIconW`, `LoadImageW` for resources.
- Bitmap → pixels: `CreateCompatibleDC(None) -> HDC`; `SelectObject(hdc, hbm.into())`; `GetObjectW(hbm.into(), size_of::<BITMAP>() as i32, Some(&mut bm as *mut _ as *mut c_void))`; `BITMAPINFO` with `bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32`, `biWidth`, `biHeight` (negative = top-down), `biPlanes = 1`, `biBitCount = 32`, `biCompression = BI_RGB.0`; `GetDIBits(hdc, hbm, 0, height as u32, Some(buf.as_mut_ptr() as *mut c_void), &mut bmi, DIB_RGB_COLORS)`; then BGRA → RGBA swap (alpha is only valid for 32bpp icons after `GetIconInfo`; mask bitmap is monochrome). `CreateDIBSection` alternative for direct pixel access. `DeleteObject`, `DeleteDC`.
- `DrawIconEx(hdc, x, y, hIcon, cx, cy, 0, None, DI_NORMAL) -> Result<()>` for drawing onto a `HDC` (e.g. `CreateCompatibleBitmap` + `CreateCompatibleDC`).

Traps: `SHGetFileInfoW` returns `usize` (0 = fail, no `Result`); icons from `SHGetFileInfoW`/`ExtractIconExW` must be destroyed, but `SHGSI_ICON` stock icons also caller-owned; `HICON`/`HBITMAP`/`HGDIOBJ` are distinct newtypes (`.into()`/`HGDIOBJ(hbm.0)` to pass to `SelectObject`/`DeleteObject`); 32bpp `GetDIBits` without `biHeight` negative gives bottom-up rows; no alpha for monochrome resources; GDI handles are thread-affine-ish but fine on any thread with own DC; always restore `SelectObject` old handle before deleting DC; `DeleteObject` returns `BOOL` (not Result).

## 9. Console / UTF-16 (`Win32_System_Console`, `Win32_Storage_FileSystem`)

- `SetConsoleOutputCP(wCodePageID: u32) -> Result<()>` — `SetConsoleOutputCP(65001)` (UTF-8) or `CP_UTF8.0`; `SetConsoleCP(65001)` for input.
- `WriteConsoleW(hConsoleOutput: HANDLE, lpBuffer: &[u16], lpNumberOfCharsWritten: Option<*mut u32>, lpReserved: Option<*const c_void>) -> Result<()>` — write UTF-16 code units directly; length is **code units**, not bytes.
- `GetStdHandle(nStdHandle: STD_HANDLE) -> Result<HANDLE>` (`STD_OUTPUT_HANDLE`, `.0 = -11i32 as u32`); `GetConsoleMode(h, &mut mode) -> Result<()>`; `SetConsoleMode(h, mode) -> Result<()>` (enable `ENABLE_VIRTUAL_TERMINAL_PROCESSING`); `SetConsoleTextAttribute(h, CONSOLE_CHARACTER_ATTRIBUTES)`; `GetConsoleScreenBufferInfo(h, &mut info) -> Result<()>`.
- `WriteFile(hFile: HANDLE, lpBuffer: Option<&[u8]>, lpNumberOfBytesWritten: Option<*mut u32>, lpOverlapped: Option<*mut OVERLAPPED>) -> Result<()>` (`Win32_Storage_FileSystem`) — **bytes**, for redirected stdout/pipes; does not interpret UTF-8; when stdout is redirected to a pipe, `WriteConsoleW` fails with `ERROR_INVALID_HANDLE` → detect with `GetConsoleMode` and fall back to `WriteFile` of a UTF-16 or UTF-8 encoding.
- `ReadConsoleW(hConsoleInput, &mut [u16], &mut read, None) -> Result<()>`; `AttachConsole(ATTACH_PARENT_PROCESS.0 = 0xFFFFFFFF)`, `AllocConsole()`.

Traps: `WriteConsoleW` requires a real console handle (`GetStdHandle` may be `INVALID_HANDLE_VALUE` when launched detached); `SetConsoleOutputCP(65001)` does not change `WriteConsoleW` (it always expects UTF-16) — it changes `WriteFile`/`WriteConsoleA` interpretation; `WriteFile`'s slice is `u8`; Windows 11 console supports VT sequences after `ENABLE_VIRTUAL_TERMINAL_PROCESSING`; Rust `std::io::stdout()` writes UTF-8 via `WriteFile`, so mixing it with `WriteConsoleW` interleaves badly — pick one path.

## 10. Elevation (`Win32_UI_Shell`, `Win32_System_Threading`, `Win32_Security`)

- `IsUserAnAdmin() -> windows_core::BOOL` (`Win32::UI::Shell`, `shell32.dll`) — one-liner, but deprecated/known wrong for filtered tokens and split tokens; returns nonzero if token has Administrators group enabled.
- Robust: `OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) -> Result<()>` (`Win32_System_Threading`); then a **two-call** `GetTokenInformation(token, TokenElevation, Some(buf.as_mut_ptr() as *mut c_void), buf.len() as u32, &mut needed) -> Result<()>` — first call fails with `ERROR_INSUFFICIENT_BUFFER` (122) and sets `needed`, allocate `Vec<u8>` of `needed`, re-call; read `TOKEN_ELEVATION { TokenIsElevated: u32 }` (nonzero = elevated). `CloseHandle(token)?`.
- Group membership: `AllocateAndInitializeSid(&SECURITY_NT_AUTHORITY, 2, SECURITY_BUILTIN_DOMAIN_RID, DOMAIN_ALIAS_RID_ADMINS, 0, 0, 0, 0, 0, 0, &mut sid) -> Result<()>`; `CheckTokenMembership(None, sid, &mut is_member) -> Result<()>`; `FreeSid(sid)`. (`Win32_Security` + `Win32_Security_Authorization`; `CheckTokenMembership` takes `Option<HANDLE>` where `None` = current effective token).
- `GetTokenInformation` returns `Result<()>` (Win32 BOOL wrapped); `TokenIntegrityLevel` for high-integrity check; `GetCurrentProcess() -> HANDLE` is a pseudo-handle `(-1)` — **never** `CloseHandle` it.

Traps: `IsUserAnAdmin` is a `BOOL` not `Result`; `GetTokenInformation` needs `Win32_Security`; `OpenProcessToken` in `Threading` not `Security`; token handles must be closed; `TOKEN_ELEVATION` layout is one `u32`; `IsUserAnAdmin` can be true for a non-elevated admin on a split-token account (check `TokenElevation` for actual UAC elevation).

## 11. Mutex / Named pipes / Window messages

- Mutex (`Win32_System_Threading`): `CreateMutexW(None, false, w!("Global\\BCUninstallerRust")) -> Result<HANDLE>`; `GetLastError() == ERROR_ALREADY_EXISTS (183)` → another instance (`CreateMutexW` returns `Ok` even when existed); `ReleaseMutex(h) -> Result<()>`; `CloseHandle(h)?`. Named event: `CreateEventW(Some(&sa), true /* manual reset */, false, w!("name")) -> Result<HANDLE>`; `SetEvent`, `ResetEvent`, `WaitForSingleObject`; `CloseHandle`. `Global\\` requires `SeCreateGlobalPrivilege` for non-elevated/service; use `Local\\` for per-session.
- Named pipes (`Win32_System_Pipes`): server `CreateNamedPipeW<P0>(lpName: P0, dwOpenMode: FILE_FLAGS_AND_ATTRIBUTES, dwPipeMode: NAMED_PIPE_MODE, nMaxInstances: u32, nOutBufferSize: u32, nInBufferSize: u32, nDefaultTimeOut: u32, lpSecurityAttributes: Option<*const SECURITY_ATTRIBUTES>) -> HANDLE` — note: **returns `HANDLE` directly, no `Result`**; check `INVALID_HANDLE_VALUE` (`h.0 == -1isize as *mut c_void` / `h == INVALID_HANDLE_VALUE`). `dwOpenMode = PIPE_ACCESS_DUPLEX.0 | FILE_FLAG_FIRST_PIPE_INSTANCE.0`, `dwPipeMode = PIPE_TYPE_BYTE.0 | PIPE_READMODE_BYTE.0 | PIPE_WAIT.0`. Then `ConnectNamedPipe(h, None) -> Result<()>` (blocks; `ERROR_PIPE_CONNECTED` = 535 is also success), `ReadFile`/`WriteFile` on the `HANDLE`, `DisconnectNamedPipe(h) -> Result<()>`, `CloseHandle`. Client: `CreateFileW(w!("\\\\.\\pipe\\name"), GENERIC_READ | GENERIC_WRITE, 0, None, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, None) -> Result<HANDLE>`; `WaitNamedPipeW(w!("\\\\.\\pipe\\name"), 5000)`; `CreatePipe(&mut read, &mut write, None, 0) -> Result<()>` (anonymous pipe, `bInheritHandle` via `SECURITY_ATTRIBUTES`; pipes for child stdio → `STARTUPINFOW.hStdOutput` + `STARTF_USESTDHANDLES`).
- Messages (`Win32_UI_WindowsAndMessaging`): `RegisterClassExW(&WNDCLASSEXW { cbSize, lpfnWndProc: Some(wndproc), hInstance, lpszClassName: w!("…"), ..Default::default() }) -> u16` (atom, 0 = fail); `CreateWindowExW(0, w!("cls"), w!("title"), WS_OVERLAPPEDWINDOW, x, y, w, h, None, None, Some(hinstance), None) -> Result<HWND>`; `GetMessageW(&mut msg, None, 0, 0) -> BOOL` (loop while nonzero; `-1` = error); `DispatchMessageW(&msg)`; `DefWindowProcW(hwnd, msg, wparam, lparam)`; `PostMessageW(hwnd, WM_APP + 1, wparam, lparam) -> Result<()>`; `PostThreadMessageW(thread_id, msg, wparam, lparam) -> Result<()>`; `RegisterHotKey(Some(hwnd), id, HOT_KEY_MODIFIERS, vk) -> Result<()>` (`Win32_UI_Input_KeyboardAndMouse`); `SetWindowsHookExW(WH_KEYBOARD_LL, Some(proc), None, 0) -> Result<HHOOK>` + `GetMessageW` pump + `UnhookWindowsHookEx(hhook) -> Result<()>`.
- Process-wide message to a message-only window (`HWND_MESSAGE = HWND(-3isize as *mut c_void)` as parent) for single-instance handoff; `WM_COPYDATA` via `SendMessageW(hwnd, WM_COPYDATA, Some(wparam), Some(lparam))`.

Traps: `CreateNamedPipeW` is the one pipe API that does **not** return `Result`; `ConnectNamedPipe` on a blocking pipe blocks the thread — use overlapped + `WaitForSingleObject`/IOCP for a server loop, or one thread per connection; `PIPE_ACCESS_DUPLEX` and `PIPE_TYPE_BYTE` are `u32` flags in `FILE_FLAGS_AND_ATTRIBUTES`/`NAMED_PIPE_MODE` newtypes (`.0` to OR); `CreatePipe` pipes are anonymous and not named; message loops must handle `WM_QUIT`; `WNDCLASSEXW.lpfnWndProc` is `Option<WNDPROC>`; `GetMessageW` returns `BOOL` (`-1` is truthy as bool in Win32 sense — check `msg.wParam`/`GetLastError`); hooks require a message pump on the installing thread.

## Semantic traps (cross-cutting)

1. **String encoding** — everything is UTF-16LE. `PCWSTR` = read-only NUL-terminated `*const u16`; `PWSTR` = writable out-buffer `*mut u16`; `HSTRING` owns and is NUL-terminated; `BSTR` has a 4-byte byte-length prefix and is NUL-terminated. `w!("...")` produces a `PCWSTR` literal. Never pass Rust `&str`/`String` directly; use `HSTRING::from(s)` or `w!` for literals. MSI/Reg/Console lengths are in `u16` **characters**, file/pipes lengths in bytes.
2. **Return types are inconsistent by design** — `Reg*` → `WIN32_ERROR`; `Msi*` → `u32` error code (0 success); `MsiGet*Path` → `INSTALLSTATE`; `SHGetFileInfoW` → `usize`; `WaitForSingleObject` → `WAIT_EVENT`; `IsUserAnAdmin` → `BOOL`; `CreateNamedPipeW` → bare `HANDLE`; `CoInitializeEx`/`CoInitialize` → bare `HRESULT`; `GetLastError` → `WIN32_ERROR`; most others → `windows_core::Result<T>`. `Result` conversions set `Error::from_win32()`; `WIN32_ERROR` and `HRESULT` both wrap `i32` (`WIN32_ERROR(0)` vs `HRESULT(0)`), don't compare across.
3. **HRESULT vs Win32 codes** — COM/WinRT return `HRESULT` (`S_OK=0`, `S_FALSE=1` success; `E_*` failures; `HRESULT_FROM_WIN32(ERROR_ACCESS_DENIED)` = `0x80070005`). Win32 functions set thread `GetLastError()` (`ERROR_*`) and most generated `Result` wrappers translate it. A raw `WIN32_ERROR(5)` is not an `HRESULT`; use `HRESULT::from_win32(e.0)` when mixing. `CoInitializeEx` may return `RPC_E_CHANGED_MODE` if the apartment was already initialized elsewhere (treat as usable but don't call `CoUninitialize`).
4. **COM apartment** — call `CoInitializeEx(None, COINIT_MULTITHREADED)` (or `COINIT_APARTMENTTHREADED`) once per thread before any COM object (`ITaskService`, `IWbemLocator`, shell COM). Balance with `CoUninitialize()`. Shell APIs (`SHGetKnownFolderPath`, `SHGetFileInfoW`, `ShellExecuteExW`) don't require COM init in general but shell extensions do; STA thread must pump messages (`OleInitialize` for drag/drop, clipboard).
5. **SAFETY** — every generated call is `pub unsafe fn`. Requirements: pointers valid for the call; output buffers sized to at least the requested length; strings NUL-terminated; `HANDLE`/`HKEY`/`MSIHANDLE`/COM pointers owned and closed; `cbSize`/`cbStruct` fields set on every `*INFO*`/`*EX*` struct; struct `Default::default()` is fine but size fields are zero — set them. `[u16; 39]` MSI buffers must be exactly 39 units.
6. **HANDLE ownership** — Win32 `HANDLE`/`HWND`/`HKEY`/`SC_HANDLE`/`HICON`/`HBITMAP`/`HMODULE` newtypes have **no** `Drop`: call `CloseHandle`, `RegCloseKey`, `CloseServiceHandle`, `DeleteObject`, `DestroyIcon`, `FreeLibrary`, `MSI` `MsiCloseHandle` explicitly. `GetIconInfo` bitmaps, `SHGetKnownFolderPath` `PWSTR` (`CoTaskMemFree`), `FormatMessageW` buffers (`LocalFree`), `CommandLineToArgvW` (`LocalFree`) all transfer ownership. Pseudo-handles (`GetCurrentProcess()`, `GetStdHandle(...)` when console) must not be closed.
7. **Two-call sizing** — Reg (`ERROR_MORE_DATA`), MSI (`ERROR_MORE_DATA`), `GetTokenInformation`/`EnumServicesStatusExW`/`QueryServiceConfigW` (`ERROR_INSUFFICIENT_BUFFER` + `needed`), WinRT `Size()`/`First()` returns `Result`. Always loop or retry on the second call; between calls another thread can change the value (loop with bounded retry count).
8. **`Param<PCWSTR>`** — accepts `PCWSTR`, `&HSTRING`, `PWSTR`, `None` (generates null) via `windows_core::Param`; primitives like `u32` are by value, flags are newtypes (`KEY_READ`, `CLSCTX_INPROC_SERVER`, `SC_MANAGER_ALL_ACCESS`) and `Option<u32>` for reserved params. Generic `P0, P1…` params infer.
9. **`windows` feature tree is strict** — `Win32_System_TaskScheduler` does *not* pull `Win32_System_Com` or `Variant`; add both. `Management_Deployment` does not pull `Foundation` (add `Foundation` + `Foundation_Collections` for iterables). `Win32_UI_Shell` does not pull `Win32_System_Com` (needed for `CoTaskMemFree`; `GUID::from_u128` is core). `Win32_Security_Authorization` pulls `Win32_Security`.
10. **WinRT async** — `PackageManager::RemovePackageAsync` returns `IAsyncOperationWithProgress`; you must block on it (`join()?`, returns `Result<DeploymentResult>`) or `.await`; blocking the UI thread deadlocks, and WinRT calls need a WinRT-aware thread (MTA via `RoInitialize`/`CoInitializeEx`).
11. **Deprecations** — `IsUserAnAdmin` deprecated for token-elevation logic; `SHGetFolderPathW` superseded by `SHGetKnownFolderPath`; `MsiQueryProductStateW` only per-machine context — use `MsiEnumProductsExW` + `MsiGetProductInfoExW` for per-user MSI products; `ITaskScheduler` is legacy vs `ITaskService`.

## Primary sources

- Crate & repo: <https://crates.io/crates/windows/0.101.0>, <https://docs.rs/windows/0.101.0/windows/>, <https://github.com/microsoft/windows-rs>, <https://microsoft.github.io/windows-docs-rs/> (searchable generated signatures; matches 0.101 source).
- Registry: <https://learn.microsoft.com/en-us/windows/win32/api/winreg/nf-winreg-regopenkeyexw>, <https://learn.microsoft.com/en-us/windows/win32/api/winreg/nf-winreg-regenumvaluew>, <https://learn.microsoft.com/en-us/windows/win32/api/winreg/nf-winreg-regqueryvalueexw>, <https://learn.microsoft.com/en-us/windows/win32/sysinfo/registry-value-types>.
- Shell/process/jobs: <https://learn.microsoft.com/en-us/windows/win32/api/shellapi/nf-shellapi-shellexecuteexw>, <https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-createprocessw>, <https://learn.microsoft.com/en-us/windows/win32/api/jobapi2/nf-jobapi2-assignprocesstojobobject>, <https://learn.microsoft.com/en-us/windows/win32/api/shlobj_core/nf-shlobj_core-shgetknownfolderpath>, <https://learn.microsoft.com/en-us/windows/win32/shell/knownfolderid>.
- MSI: <https://learn.microsoft.com/en-us/windows/win32/api/msi/nf-msi-msienumproductsexw>, <https://learn.microsoft.com/en-us/windows/win32/api/msi/nf-msi-msigetproductinfoexw>, <https://learn.microsoft.com/en-us/windows/win32/api/msi/nf-msi-msirecordgetstringw>, <https://learn.microsoft.com/en-us/windows/win32/msi/product-information-properties>.
- Services/Tasks: <https://learn.microsoft.com/en-us/windows/win32/api/winsvc/nf-winsvc-enumservicesstatusexw>, <https://learn.microsoft.com/en-us/windows/win32/api/winsvc/nf-winsvc-queryservicestatusex>, <https://learn.microsoft.com/en-us/windows/win32/taskschd/taskservice>, <https://learn.microsoft.com/en-us/windows/win32/taskschd/itaskservice>.
- WMI: <https://learn.microsoft.com/en-us/windows/win32/wmisdk/iwbemlocator>, <https://learn.microsoft.com/en-us/windows/win32/wmisdk/iwbemservices>, <https://learn.microsoft.com/en-us/windows/win32/wmisdk/example-creating-a-wmi-application>.
- WinRT: <https://learn.microsoft.com/en-us/uwp/api/windows.management.deployment.packagemanager>, <https://learn.microsoft.com/en-us/uwp/api/windows.applicationmodel.package>, <https://learn.microsoft.com/en-us/windows/win32/api/roapi/nf-roapi-roinitialize>.
- Icons/GDI: <https://learn.microsoft.com/en-us/windows/win32/api/shellapi/nf-shellapi-shgetfileinfow>, <https://learn.microsoft.com/en-us/windows/win32/api/shellapi/nf-shellapi-extracticonexw>, <https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-geticoninfo>, <https://learn.microsoft.com/en-us/windows/win32/api/wingdi/nf-wingdi-getdibits>.
- Console: <https://learn.microsoft.com/en-us/windows/win32/api/consoleapi/nf-consoleapi-setconsoleoutputcp>, <https://learn.microsoft.com/en-us/windows/console/writeconsolew>, <https://learn.microsoft.com/en-us/windows/console/setconsolemode>, <https://learn.microsoft.com/en-us/windows/console/console-code-pages>.
- Elevation: <https://learn.microsoft.com/en-us/windows/win32/api/shellapi/nf-shellapi-isuseranadmin>, <https://learn.microsoft.com/en-us/windows/win32/api/securitybaseapi/nf-securitybaseapi-gettokeninformation>, <https://learn.microsoft.com/en-us/windows/win32/api/securitybaseapi/nf-securitybaseapi-checktokenmembership>, <https://learn.microsoft.com/en-us/windows/win32/api/winnt/ns-winnt-token_elevation>.
- Sync/pipes/messages: <https://learn.microsoft.com/en-us/windows/win32/api/synchapi/nf-synchapi-createmutexw>, <https://learn.microsoft.com/en-us/windows/win32/api/namedpipeapi/nf-namedpipeapi-createnamedpipew>, <https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-registerclassexw>, <https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getmessagew>.
- Rust strings/macros: <https://github.com/microsoft/windows-rs/blob/master/crates/libs/core/src/lib.rs> (re-exports `windows-result`/`windows-strings`), <https://github.com/microsoft/windows-rs/blob/master/crates/libs/strings/src/lib.rs> (`w!`, `PCWSTR`, `HSTRING`).
