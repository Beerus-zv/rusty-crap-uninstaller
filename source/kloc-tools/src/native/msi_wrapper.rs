//! Port of `Klocman.Native.MsiWrapper` (C# `Native/MsiWrapper.cs`).
//!
//! The C# class is a P/Invoke table. Here the same entry points live as safe
//! wrappers around the `windows` crate bindings, with the MSI enums as plain
//! constants (the C# enums are plain integer values passed over the ABI).

#![allow(non_upper_case_globals)]

/// Windows error code returned by MSI APIs on success.
pub const ERROR_SUCCESS: u32 = 0;
/// `ERROR_MORE_DATA` — the buffer was too small.
pub const ERROR_MORE_DATA: u32 = 234;
/// `ERROR_NO_MORE_ITEMS` — enumeration finished.
pub const ERROR_NO_MORE_ITEMS: u32 = 259;
/// `ERROR_BAD_CONFIGURATION` — some MSI products return this.
pub const ERROR_BAD_CONFIGURATION: u32 = 1610;

// INSTALLSTATE
pub const INSTALLSTATE_NOTUSED: i32 = -7;
pub const INSTALLSTATE_BADCONFIG: i32 = -6;
pub const INSTALLSTATE_INCOMPLETE: i32 = -5;
pub const INSTALLSTATE_SOURCEABSENT: i32 = -4;
pub const INSTALLSTATE_MOREDATA: i32 = -3;
pub const INSTALLSTATE_INVALIDARG: i32 = -2;
pub const INSTALLSTATE_UNKNOWN: i32 = -1;
pub const INSTALLSTATE_BROKEN: i32 = 0;
pub const INSTALLSTATE_ADVERTISED: i32 = 1;
pub const INSTALLSTATE_REMOVED: i32 = 1;
pub const INSTALLSTATE_ABSENT: i32 = 2;
pub const INSTALLSTATE_LOCAL: i32 = 3;
pub const INSTALLSTATE_SOURCE: i32 = 4;
pub const INSTALLSTATE_DEFAULT: i32 = 5;

// INSTALLFEATUREATTRIBUTE
pub const INSTALLFEATUREATTRIBUTE_FAVORLOCAL: u32 = 1 << 0;
pub const INSTALLFEATUREATTRIBUTE_FAVORSOURCE: u32 = 1 << 1;
pub const INSTALLFEATUREATTRIBUTE_FOLLOWPARENT: u32 = 1 << 2;
pub const INSTALLFEATUREATTRIBUTE_FAVORADVERTISE: u32 = 1 << 3;
pub const INSTALLFEATUREATTRIBUTE_DISALLOWADVERTISE: u32 = 1 << 4;
pub const INSTALLFEATUREATTRIBUTE_NOUNSUPPORTEDADVERTISE: u32 = 1 << 5;

// INSTALLLEVEL
pub const INSTALLLEVEL_DEFAULT: u32 = 0;
pub const INSTALLLEVEL_MINIMUM: u32 = 1;
pub const INSTALLLEVEL_MAXIMUM: u32 = 0xFFFF;

// INSTALLLOGMODE — C# `1 << (0x00 >> 24)` etc. all evaluate to `1 << 0` = 1
// except PROGRESS (0x0A >> 24 = 0 -> 1), INITIALIZE/VERBOSE (0x0C -> 1) and
// TERMINATE (0x0D >> 24 = 0 -> 1), SHOWDIALOG (0x0E -> 1). The C# constants
// are therefore all 1; they are reproduced verbatim.
pub const INSTALLLOGMODE_FATALEXIT: u32 = 1;
pub const INSTALLLOGMODE_ERROR: u32 = 1;
pub const INSTALLLOGMODE_WARNING: u32 = 1;
pub const INSTALLLOGMODE_USER: u32 = 1;
pub const INSTALLLOGMODE_INFO: u32 = 1;
pub const INSTALLLOGMODE_RESOLVESOURCE: u32 = 1;
pub const INSTALLLOGMODE_OUTOFDISKSPACE: u32 = 1;
pub const INSTALLLOGMODE_ACTIONSTART: u32 = 1;
pub const INSTALLLOGMODE_ACTIONDATA: u32 = 1;
pub const INSTALLLOGMODE_COMMONDATA: u32 = 1;
pub const INSTALLLOGMODE_PROPERTYDUMP: u32 = 1;
pub const INSTALLLOGMODE_VERBOSE: u32 = 1;
pub const INSTALLLOGMODE_PROGRESS: u32 = 1;
pub const INSTALLLOGMODE_INITIALIZE: u32 = 1;
pub const INSTALLLOGMODE_TERMINATE: u32 = 1;
pub const INSTALLLOGMODE_SHOWDIALOG: u32 = 1;

// INSTALLMESSAGE
pub const INSTALLMESSAGE_FATALEXIT: i32 = 0x0000_0000;
pub const INSTALLMESSAGE_ERROR: i32 = 0x0100_0000;
pub const INSTALLMESSAGE_WARNING: i32 = 0x0200_0000;
pub const INSTALLMESSAGE_USER: i32 = 0x0300_0000;
pub const INSTALLMESSAGE_INFO: i32 = 0x0400_0000;
pub const INSTALLMESSAGE_FILESINUSE: i32 = 0x0500_0000;
pub const INSTALLMESSAGE_RESOLVESOURCE: i32 = 0x0600_0000;
pub const INSTALLMESSAGE_OUTOFDISKSPACE: i32 = 0x0700_0000;
pub const INSTALLMESSAGE_ACTIONSTART: i32 = 0x0800_0000;
pub const INSTALLMESSAGE_ACTIONDATA: i32 = 0x0900_0000;
pub const INSTALLMESSAGE_PROGRESS: i32 = 0x0A00_0000;
pub const INSTALLMESSAGE_COMMONDATA: i32 = 0x0B00_0000;
pub const INSTALLMESSAGE_INITIALIZE: i32 = 0x0C00_0000;
pub const INSTALLMESSAGE_TERMINATE: i32 = 0x0D00_0000;
pub const INSTALLMESSAGE_SHOWDIALOG: i32 = 0x0E00_0000;

// INSTALLMODE
pub const INSTALLMODE_NOSOURCERESOLUTION: i32 = -3;
pub const INSTALLMODE_NODETECTION: i32 = -2;
pub const INSTALLMODE_EXISTING: i32 = -1;
pub const INSTALLMODE_DEFAULT: i32 = 0;

// INSTALLTYPE
pub const INSTALLTYPE_DEFAULT: i32 = 0;
pub const INSTALLTYPE_NETWORK_IMAGE: i32 = 1;

// INSTALLUILEVEL
pub const INSTALLUILEVEL_NOCHANGE: i32 = 0;
pub const INSTALLUILEVEL_DEFAULT: i32 = 1;
pub const INSTALLUILEVEL_NONE: i32 = 2;
pub const INSTALLUILEVEL_BASIC: i32 = 3;
pub const INSTALLUILEVEL_REDUCED: i32 = 4;
pub const INSTALLUILEVEL_FULL: i32 = 5;
pub const INSTALLUILEVEL_ENDDIALOG: i32 = 0x80;
pub const INSTALLUILEVEL_PROGRESSONLY: i32 = 0x40;

// MSICOLINFO
pub const MSICOLINFO_NAMES: i32 = 0;
pub const MSICOLINFO_TYPES: i32 = 1;

// MSICONDITION
pub const MSICONDITION_FALSE: i32 = 0;
pub const MSICONDITION_TRUE: i32 = 1;
pub const MSICONDITION_NONE: i32 = 2;
pub const MSICONDITION_ERROR: i32 = 3;

// MSICOSTTREE
pub const MSICOSTTREE_SELFONLY: i32 = 0;
pub const MSICOSTTREE_CHILDREN: i32 = 1;
pub const MSICOSTTREE_PARENTS: i32 = 2;
pub const MSICOSTTREE_RESERVED: i32 = 3;

// MSIDBSTATE
pub const MSIDBSTATE_ERROR: i32 = -1;
pub const MSIDBSTATE_READ: i32 = 0;
pub const MSIDBSTATE_WRITE: i32 = 1;

// MSIMODIFY
pub const MSIMODIFY_SEEK: i32 = -1;
pub const MSIMODIFY_REFRESH: i32 = 0;
pub const MSIMODIFY_INSERT: i32 = 1;
pub const MSIMODIFY_UPDATE: i32 = 2;
pub const MSIMODIFY_ASSIGN: i32 = 3;
pub const MSIMODIFY_REPLACE: i32 = 4;
pub const MSIMODIFY_MERGE: i32 = 5;
pub const MSIMODIFY_DELETE: i32 = 6;
pub const MSIMODIFY_INSERT_TEMPORARY: i32 = 7;
pub const MSIMODIFY_VALIDATE: i32 = 8;
pub const MSIMODIFY_VALIDATE_NEW: i32 = 9;
pub const MSIMODIFY_VALIDATE_FIELD: i32 = 10;
pub const MSIMODIFY_VALIDATE_DELETE: i32 = 11;

// REINSTALLMODE
pub const REINSTALLMODE_REPAIR: u32 = 0x0000_0001;
pub const REINSTALLMODE_FILEMISSING: u32 = 0x0000_0002;
pub const REINSTALLMODE_FILEOLDERVERSION: u32 = 0x0000_0004;
pub const REINSTALLMODE_FILEEQUALVERSION: u32 = 0x0000_0008;
pub const REINSTALLMODE_FILEEXACT: u32 = 0x0000_0010;
pub const REINSTALLMODE_FILEVERIFY: u32 = 0x0000_0020;
pub const REINSTALLMODE_FILEREPLACE: u32 = 0x0000_0040;
pub const REINSTALLMODE_MACHINEDATA: u32 = 0x0000_0080;
pub const REINSTALLMODE_USERDATA: u32 = 0x0000_0100;
pub const REINSTALLMODE_SHORTCUT: u32 = 0x0000_0200;
pub const REINSTALLMODE_PACKAGE: u32 = 0x0000_0400;

// USERINFOSTATE
pub const USERINFOSTATE_MOREDATA: i32 = -3;
pub const USERINFOSTATE_INVALIDARG: i32 = -2;
pub const USERINFOSTATE_UNKNOWN: i32 = -1;
pub const USERINFOSTATE_ABSENT: i32 = 0;
pub const USERINFOSTATE_PRESENT: i32 = 1;

// MSIINSTALLCONTEXT
pub const MSIINSTALLCONTEXT_FIRSTVISIBLE: u32 = 0;
pub const MSIINSTALLCONTEXT_NONE: u32 = 0;
pub const MSIINSTALLCONTEXT_USERMANAGED: u32 = 0x1;
pub const MSIINSTALLCONTEXT_USERUNMANAGED: u32 = 0x2;
pub const MSIINSTALLCONTEXT_MACHINE: u32 = 0x4;
pub const MSIINSTALLCONTEXT_ALL: u32 =
    MSIINSTALLCONTEXT_USERMANAGED | MSIINSTALLCONTEXT_USERUNMANAGED | MSIINSTALLCONTEXT_MACHINE;
pub const MSIINSTALLCONTEXT_ALLUSERMANAGED: u32 = 0x8;

/// C# `MAX_FEATURE_CHARS`.
pub const MAX_FEATURE_CHARS: usize = 38;
/// C# `MSIDBOPEN_*`.
pub const MSIDBOPEN_READONLY: &str = "0";
pub const MSIDBOPEN_TRANSACT: &str = "1";
pub const MSIDBOPEN_DIRECT: &str = "2";
pub const MSIDBOPEN_CREATE: &str = "3";
pub const MSIDBOPEN_CREATEDIRECT: &str = "4";

/// C# `MsiWrapper.INSTALLPROPERTY` — named property strings.
pub mod install_property {
    pub const PACKAGENAME: &str = "PackageName";
    pub const TRANSFORMS: &str = "Transforms";
    pub const LANGUAGE: &str = "Language";
    pub const PRODUCTNAME: &str = "ProductName";
    pub const ASSIGNMENTTYPE: &str = "AssignmentType";
    pub const PACKAGECODE: &str = "PackageCode";
    pub const VERSION: &str = "Version";
    pub const PRODUCTICON: &str = "ProductIcon";
    pub const INSTALLEDPRODUCTNAME: &str = "InstalledProductName";
    pub const VERSIONSTRING: &str = "VersionString";
    pub const HELPLINK: &str = "HelpLink";
    pub const HELPTELEPHONE: &str = "HelpTelephone";
    pub const INSTALLLOCATION: &str = "InstallLocation";
    pub const INSTALLSOURCE: &str = "InstallSource";
    pub const INSTALLDATE: &str = "InstallDate";
    pub const PUBLISHER: &str = "Publisher";
    pub const LOCALPACKAGE: &str = "LocalPackage";
    pub const URLINFOABOUT: &str = "URLInfoAbout";
    pub const URLUPDATEINFO: &str = "URLUpdateInfo";
    pub const VERSIONMINOR: &str = "VersionMinor";
    pub const VERSIONMAJOR: &str = "VersionMajor";
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn read_wide(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
}

#[cfg(windows)]
pub fn msi_enum_products(index: u32) -> Result<String, u32> {
    use windows::core::PWSTR;
    use windows::Win32::System::ApplicationInstallationAndServicing::MsiEnumProductsW;
    let mut buf = [0u16; 39];
    // SAFETY: buf is a 39-wide buffer as required by API (38 char GUID + NUL).
    let code = unsafe { MsiEnumProductsW(index, PWSTR(buf.as_mut_ptr())) };
    if code == 0 {
        Ok(read_wide(&buf))
    } else {
        Err(code)
    }
}

#[cfg(not(windows))]
pub fn msi_enum_products(_index: u32) -> Result<String, u32> {
    Err(ERROR_NO_MORE_ITEMS)
}

#[cfg(windows)]
pub fn msi_get_product_info(product: &str, attribute: &str) -> Option<String> {
    use windows::core::PWSTR;
    use windows::Win32::System::ApplicationInstallationAndServicing::MsiGetProductInfoW;
    let product_w = wide(product);
    let attribute_w = wide(attribute);
    let mut buf = [0u16; 512];
    let mut len: u32 = 512;
    // SAFETY: input strings NUL-terminated; buf is 512 wide and len states it.
    let code = unsafe {
        MsiGetProductInfoW(
            windows::core::PCWSTR(product_w.as_ptr()),
            windows::core::PCWSTR(attribute_w.as_ptr()),
            Some(PWSTR(buf.as_mut_ptr())),
            Some(&mut len),
        )
    };
    if code != 0 {
        return None;
    }
    let used = (len as usize).min(buf.len());
    let str_len = buf[..used].iter().position(|&c| c == 0).unwrap_or(used);
    Some(String::from_utf16_lossy(&buf[..str_len]))
}

#[cfg(not(windows))]
pub fn msi_get_product_info(_product: &str, _attribute: &str) -> Option<String> {
    None
}

#[cfg(windows)]
pub fn msi_get_product_code(component: &str) -> Option<String> {
    use windows::core::PWSTR;
    use windows::Win32::System::ApplicationInstallationAndServicing::MsiGetProductCodeW;
    let component_w = wide(component);
    let mut buf = [0u16; 40];
    // SAFETY: buf is sized for a 39-char GUID + NUL as the C# does.
    let code = unsafe {
        MsiGetProductCodeW(
            windows::core::PCWSTR(component_w.as_ptr()),
            PWSTR(buf.as_mut_ptr()),
        )
    };
    if code == 0 {
        Some(read_wide(&buf))
    } else {
        None
    }
}

#[cfg(not(windows))]
pub fn msi_get_product_code(_component: &str) -> Option<String> {
    None
}

#[cfg(windows)]
pub fn msi_enum_components(index: u32) -> Result<String, u32> {
    use windows::core::PWSTR;
    use windows::Win32::System::ApplicationInstallationAndServicing::MsiEnumComponentsW;
    let mut buf = [0u16; 40];
    // SAFETY: buf is a 40-wide buffer as required by the API.
    let code = unsafe { MsiEnumComponentsW(index, PWSTR(buf.as_mut_ptr())) };
    if code == 0 {
        Ok(read_wide(&buf))
    } else {
        Err(code)
    }
}

#[cfg(not(windows))]
pub fn msi_enum_components(_index: u32) -> Result<String, u32> {
    Err(ERROR_NO_MORE_ITEMS)
}

/// Returns `(state_i32, path)`; path is the buffer contents after the call.
#[cfg(windows)]
pub fn msi_get_component_path(product: &str, component: &str) -> (i32, String) {
    use windows::core::PWSTR;
    use windows::Win32::System::ApplicationInstallationAndServicing::MsiGetComponentPathW;
    let product_w = wide(product);
    let component_w = wide(component);
    let mut buf = [0u16; 512];
    let mut len: u32 = 512;
    // SAFETY: inputs NUL-terminated; buf 512 wide with len = capacity.
    let state = unsafe {
        MsiGetComponentPathW(
            windows::core::PCWSTR(product_w.as_ptr()),
            windows::core::PCWSTR(component_w.as_ptr()),
            Some(PWSTR(buf.as_mut_ptr())),
            Some(&mut len),
        )
    };
    let used = (len as usize).min(buf.len());
    let str_len = buf[..used].iter().position(|&c| c == 0).unwrap_or(used);
    (state.0, String::from_utf16_lossy(&buf[..str_len]))
}

#[cfg(not(windows))]
pub fn msi_get_component_path(_product: &str, _component: &str) -> (i32, String) {
    (INSTALLSTATE_UNKNOWN, String::new())
}

#[cfg(windows)]
pub fn msi_query_product_state(product: &str) -> i32 {
    use windows::Win32::System::ApplicationInstallationAndServicing::MsiQueryProductStateW;
    let product_w = wide(product);
    // SAFETY: product is NUL-terminated.
    unsafe { MsiQueryProductStateW(windows::core::PCWSTR(product_w.as_ptr())).0 }
}

#[cfg(not(windows))]
pub fn msi_query_product_state(_product: &str) -> i32 {
    INSTALLSTATE_UNKNOWN
}

/// `MsiGetFileSignatureInformation`: returns the DER-encoded signer
/// certificate on success. The C# side wraps this in `X509Certificate2`;
/// here the raw encoded certificate is returned for the engine layer to parse.
#[cfg(windows)]
pub fn msi_get_file_signature_information(signed_object_path: &str) -> Option<Vec<u8>> {
    use windows::Win32::Security::Cryptography::CERT_CONTEXT;
    use windows::Win32::System::ApplicationInstallationAndServicing::MsiGetFileSignatureInformationW;
    let path_w = wide(signed_object_path);
    let mut cert: *mut CERT_CONTEXT = std::ptr::null_mut();
    let mut hash: u8 = 0;
    let mut pcb: u32 = 0;
    // SAFETY: out pointers valid; hash buffer is null with size 0 (ignored).
    let result = unsafe {
        MsiGetFileSignatureInformationW(
            windows::core::PCWSTR(path_w.as_ptr()),
            0,
            &mut cert,
            Some(&mut hash),
            Some(&mut pcb),
        )
    };
    if result.is_err() || cert.is_null() {
        return None;
    }
    // SAFETY: cert is a live CERT_CONTEXT allocated by MSI; we copy its bytes
    // before freeing it with CertFreeCertificateContext.
    let der = unsafe {
        let ctx = &*cert;
        let slice = if ctx.pbCertEncoded.is_null() || ctx.cbCertEncoded == 0 {
            Vec::new()
        } else {
            std::slice::from_raw_parts(ctx.pbCertEncoded, ctx.cbCertEncoded as usize)
                .to_vec()
        };
        let _ = windows::Win32::Security::Cryptography::CertFreeCertificateContext(Some(cert));
        slice
    };
    if der.is_empty() { None } else { Some(der) }
}

#[cfg(not(windows))]
pub fn msi_get_file_signature_information(_signed_object_path: &str) -> Option<Vec<u8>> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enum_products_smoke() {
        // Never panics; index past the end yields an error code.
        let _ = msi_enum_products(0);
        assert!(msi_enum_products(u32::MAX).is_err());
        assert!(msi_enum_components(u32::MAX).is_err());
    }

    #[test]
    fn product_info_smoke() {
        // Unknown product returns None.
        assert!(msi_get_product_info(
            "{00000000-0000-0000-0000-000000000000}",
            install_property::PRODUCTNAME
        )
        .is_none());
        assert_eq!(msi_query_product_state("{00000000-0000-0000-0000-000000000000}"), INSTALLSTATE_UNKNOWN);
        assert!(msi_get_file_signature_information("Z:\\nope\\nope.exe").is_none());
    }
}
