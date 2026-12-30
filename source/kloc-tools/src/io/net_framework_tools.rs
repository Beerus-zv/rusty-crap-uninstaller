//! Port of `Klocman.IO.NetFrameworkTools` (C# `IO/NetFrameworkTools.cs`).

use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_READ};
use winreg::RegKey;

/// `NetFrameworkTools.GetInstalledFrameworkVersions`.
pub fn get_installed_framework_versions() -> Vec<String> {
    let mut results = Vec::new();
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    if let Ok(ndp_key) = hklm.open_subkey_with_flags(r"SOFTWARE\Microsoft\NET Framework Setup\NDP\", KEY_READ) {
        for net_key_name in ndp_key.enum_keys().filter_map(|r| r.ok()) {
            if !net_key_name.starts_with('v') {
                continue;
            }
            get_net_from_key(&ndp_key, &net_key_name, &mut results);
        }
    }
    results
}

fn get_net_from_key(ndp_key: &RegKey, net_key_name: &str, out: &mut Vec<String>) {
    let Ok(net_key) = ndp_key.open_subkey_with_flags(net_key_name, KEY_READ) else {
        return;
    };
    let value_names: Vec<String> = net_key.enum_values().filter_map(|r| r.ok()).map(|v| v.0).collect();
    if value_names.is_empty() || !value_names.iter().any(|v| v == "Install") {
        let sub_key_names: Vec<String> = net_key.enum_keys().filter_map(|r| r.ok()).collect();
        if sub_key_names.iter().any(|s| s == "Full") {
            let start = out.len();
            get_net_from_key(&net_key, "Full", out);
            for item in out[start..].iter_mut() {
                item.push_str(" Full");
            }
        }
        if sub_key_names.iter().any(|s| s == "Client") {
            let start = out.len();
            get_net_from_key(&net_key, "Client", out);
            for item in out[start..].iter_mut() {
                item.push_str(" Client");
            }
        }
    } else {
        // `.GetValue("Install", "")?.ToString()` — a REG_SZ/DWORD both end up
        // compared as "1".
        let install = net_key.get_value::<String, _>("Install").ok();
        if install.as_deref() == Some("1") {
            let mut version_str = net_key.get_value::<String, _>("Version").ok();
            if version_str.as_deref().map(|s| s.is_empty()).unwrap_or(true) {
                version_str = Some(net_key_name.to_string());
            }
            if let Some(v) = version_str {
                out.push(v);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_versions_without_panicking() {
        let versions = get_installed_framework_versions();
        // Any returned entry is a non-empty version string.
        for v in &versions {
            assert!(!v.is_empty());
        }
    }
}
