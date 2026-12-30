//! Minimal WMI query support used by `WmiQueries` and `SysRestore` — the C#
//! uses `System.Management` (`ManagementObjectSearcher`). This is the same
//! COM path: `IWbemLocator::ConnectServer` then `IWbemServices::ExecQuery`.

use std::collections::HashMap;

/// A WMI property value reduced to the few shapes the port reads.
#[derive(Debug, Clone, PartialEq)]
pub enum WmiValue {
    Str(String),
    UInt(u32),
    Other,
}

pub type WmiObject = HashMap<String, WmiValue>;

/// Names of the properties retrieved for a query. `Get` is called only for
/// these names; the rest of the WMI object is ignored.
pub fn query(namespace: &str, wql: &str, property_names: &[&str]) -> Result<Vec<WmiObject>, String> {
    platform::query(namespace, wql, property_names)
}

#[cfg(windows)]
mod platform {
    use super::{WmiObject, WmiValue};
    use windows::core::{BSTR, PCWSTR};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
    };
    use windows::Win32::System::Variant::{VARIANT, VT_BSTR, VT_I4, VT_UI4};
    use windows::Win32::System::Wmi::{
        IWbemClassObject, IWbemLocator, IWbemServices, WbemLocator, WBEM_FLAG_FORWARD_ONLY,
        WBEM_FLAG_RETURN_IMMEDIATELY, WBEM_INFINITE,
    };

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn query(
        namespace: &str,
        wql: &str,
        property_names: &[&str],
    ) -> Result<Vec<WmiObject>, String> {
        // SAFETY: no arguments; failure (e.g. already initialized as STA) is
        // harmless for the outbound COM calls used below.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        // SAFETY: WbemLocator is the documented COM CLSID for IWbemLocator.
        let locator: IWbemLocator = unsafe {
            CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)
                .map_err(|e| format!("WMI CoCreateInstance failed: {e}"))?
        };
        let ns_bstr = BSTR::from(namespace);
        // SAFETY: BSTRs are owned locals alive for the call.
        let services: IWbemServices = unsafe {
            locator
                .ConnectServer(
                    &ns_bstr,
                    &BSTR::new(),
                    &BSTR::new(),
                    &BSTR::new(),
                    0,
                    &BSTR::new(),
                    None,
                )
                .map_err(|e| format!("WMI ConnectServer failed: {e}"))?
        };
        // WMI returns WBEM_E_ACCESS_DENIED unless the proxy impersonates the
        // caller; System.Management sets the same blanket internally.
        // SAFETY: valid interface pointer; WinNT auth, impersonation level.
        let _ = unsafe {
            windows::Win32::System::Com::CoSetProxyBlanket(
                &services,
                10, // RPC_C_AUTHN_WINNT
                0,  // RPC_C_AUTHZ_NONE
                None,
                windows::Win32::System::Com::RPC_C_AUTHN_LEVEL_CALL,
                windows::Win32::System::Com::RPC_C_IMP_LEVEL_IMPERSONATE,
                None,
                windows::Win32::System::Com::EOAC_NONE,
            )
        };
        let wql_bstr = BSTR::from(wql);
        let lang = BSTR::from("WQL");
        // SAFETY: valid BSTRs and flags.
        let enumerator = unsafe {
            services
                .ExecQuery(
                    &lang,
                    &wql_bstr,
                    WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
                    None,
                )
                .map_err(|e| format!("WMI ExecQuery failed: {e}"))?
        };
        let mut out = Vec::new();
        loop {
            let mut objects: [Option<IWbemClassObject>; 1] = [None];
            let mut returned: u32 = 0;
            // SAFETY: array of 1 object slot with matching count; timeout
            // WBEM_INFINITE, enumerator is forward-only.
            let hr = unsafe { enumerator.Next(WBEM_INFINITE, &mut objects, &mut returned) };
            if hr.is_err() || returned == 0 {
                break;
            }
            let Some(object) = objects[0].take() else {
                continue;
            };
            let mut map = WmiObject::new();
            for &name in property_names {
                let wname = wide(name);
                let mut variant = VARIANT::default();
                // SAFETY: variant is zeroed, name is NUL-terminated; WMI
                // initializes variant on success.
                let got = unsafe {
                    object.Get(
                        PCWSTR(wname.as_ptr()),
                        0,
                        &mut variant,
                        None,
                        None,
                    )
                };
                let value = if got.is_ok() {
                    // SAFETY: vt discriminates the active union arm.
                    unsafe {
                        let inner = &variant.Anonymous.Anonymous;
                        match inner.vt {
                            VT_BSTR => {
                                let b: &BSTR = &inner.Anonymous.bstrVal;
                                WmiValue::Str(b.display().to_string())
                            }
                            VT_UI4 => WmiValue::UInt(inner.Anonymous.ulVal),
                            VT_I4 => {
                                let v = inner.Anonymous.intVal;
                                if v >= 0 {
                                    WmiValue::UInt(v as u32)
                                } else {
                                    WmiValue::Other
                                }
                            }
                            _ => WmiValue::Other,
                        }
                    }
                } else {
                    WmiValue::Other
                };
                map.insert(name.to_string(), value);
            }
            out.push(map);
        }
        Ok(out)
    }
}

#[cfg(not(windows))]
mod platform {
    use super::WmiObject;
    pub fn query(
        _namespace: &str,
        _wql: &str,
        _property_names: &[&str],
    ) -> Result<Vec<WmiObject>, String> {
        Err("WMI unavailable".to_string())
    }
}
