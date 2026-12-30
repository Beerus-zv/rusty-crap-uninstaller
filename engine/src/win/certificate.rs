//! `System.Security.Cryptography.X509Certificates.X509Certificate2` subset
//! used by `CertificateGetter`: read the Authenticode signer DER from a file
//! and verify its chain.

/// Reads the signer certificate (DER) from a signed PE file or a raw
/// certificate file, mirroring `new X509Certificate2(fileName)`.
pub fn read_certificate_from_file(path: &str) -> Option<Vec<u8>> {
    if path.is_empty() || !std::path::Path::new(path).is_file() {
        return None;
    }
    read_certificate_windows(path)
}

/// `X509Certificate2.Verify()`: build the chain with the default engine and
/// check it against the base policy.
pub fn verify_certificate_der(der: &[u8]) -> bool {
    if der.is_empty() {
        return false;
    }
    verify_certificate_windows(der)
}

#[cfg(windows)]
fn read_certificate_windows(path: &str) -> Option<Vec<u8>> {
    use std::ffi::c_void;

    use windows::Win32::Security::Cryptography::{
        CERT_QUERY_CONTENT_FLAG_CERT, CERT_QUERY_CONTENT_FLAG_PKCS7_SIGNED_EMBED,
        CERT_QUERY_CONTENT_TYPE, CERT_QUERY_CONTENT_TYPE_FLAGS, CERT_QUERY_ENCODING_TYPE,
        CERT_QUERY_FORMAT_FLAG_ALL, CERT_QUERY_FORMAT_TYPE,
        CERT_QUERY_OBJECT_FILE, CertCloseStore, CertEnumCertificatesInStore,
        CertFreeCertificateContext, CryptMsgClose, CryptQueryObject,
    };
    use windows::core::PCWSTR;

    let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    let mut encoding = CERT_QUERY_ENCODING_TYPE::default();
    let mut content = CERT_QUERY_CONTENT_TYPE::default();
    let mut format = CERT_QUERY_FORMAT_TYPE::default();
    let mut store = windows::Win32::Security::Cryptography::HCERTSTORE::default();
    let mut msg: *mut c_void = std::ptr::null_mut();
    let mut context: *mut c_void = std::ptr::null_mut();

    // SAFETY: all out pointers are valid stack locals; the path string is
    // NUL terminated and lives for the duration of the call.
    let query = unsafe {
        CryptQueryObject(
            CERT_QUERY_OBJECT_FILE,
            wide.as_ptr() as *const c_void,
            CERT_QUERY_CONTENT_TYPE_FLAGS(
                CERT_QUERY_CONTENT_FLAG_PKCS7_SIGNED_EMBED.0 | CERT_QUERY_CONTENT_FLAG_CERT.0,
            ),
            CERT_QUERY_FORMAT_FLAG_ALL,
            0,
            Some(&mut encoding),
            Some(&mut content),
            Some(&mut format),
            Some(&mut store),
            Some(&mut msg),
            Some(&mut context),
        )
    };
    if query.is_err() {
        return None;
    }
    let _ = (encoding, content, format);

    let mut der: Option<Vec<u8>> = None;
    if !store.0.is_null() {
        // SAFETY: `store` is a live HCERTSTORE owned by this call.
        let cert = unsafe { CertEnumCertificatesInStore(store, None) };
        if !cert.is_null() {
            // SAFETY: the returned pointer is a live CERT_CONTEXT.
            let bytes = unsafe {
                let ctx = &*cert;
                if !ctx.pbCertEncoded.is_null() && ctx.cbCertEncoded > 0 {
                    Some(
                        std::slice::from_raw_parts(ctx.pbCertEncoded, ctx.cbCertEncoded as usize)
                            .to_vec(),
                    )
                } else {
                    None
                }
            };
            // SAFETY: free the enumerated context we own.
            let _ = unsafe { CertFreeCertificateContext(Some(cert)) };
            der = bytes;
        }
    } else if !context.is_null() {
        // Raw .cer file: `ppvContext` is a CERT_CONTEXT.
        // SAFETY: pointer is a live CERT_CONTEXT from CryptQueryObject.
        let bytes = unsafe {
            let ctx = &*(context as *const windows::Win32::Security::Cryptography::CERT_CONTEXT);
            if !ctx.pbCertEncoded.is_null() && ctx.cbCertEncoded > 0 {
                Some(
                    std::slice::from_raw_parts(ctx.pbCertEncoded, ctx.cbCertEncoded as usize)
                        .to_vec(),
                )
            } else {
                None
            }
        };
        // SAFETY: context returned through ppvContext must be freed.
        let _ = unsafe {
            CertFreeCertificateContext(Some(
                context as *const windows::Win32::Security::Cryptography::CERT_CONTEXT,
            ))
        };
        der = bytes;
    }

    // SAFETY: message and store handles come from CryptQueryObject.
    unsafe {
        if !msg.is_null() {
            let _ = CryptMsgClose(Some(msg));
        }
        if !store.0.is_null() {
            let _ = CertCloseStore(Some(store), 0);
        }
    }
    let _ = PCWSTR(std::ptr::null());
    der
}

#[cfg(windows)]
fn verify_certificate_windows(der: &[u8]) -> bool {
    use std::mem::size_of;

    use windows::Win32::Security::Cryptography::{
        CERT_CHAIN_CONTEXT, CERT_CHAIN_PARA, CERT_CHAIN_POLICY_PARA, CERT_CHAIN_POLICY_STATUS,
        CERT_CHAIN_POLICY_BASE, CERT_CHAIN_POLICY_FLAGS, CertCreateCertificateContext,
        CertFreeCertificateChain, CertFreeCertificateContext, CertGetCertificateChain,
        CertVerifyCertificateChainPolicy, PKCS_7_ASN_ENCODING, X509_ASN_ENCODING,
    };

    // SAFETY: `der` is a valid certificate blob.
    let context = unsafe {
        CertCreateCertificateContext(
            windows::Win32::Security::Cryptography::CERT_QUERY_ENCODING_TYPE(
                X509_ASN_ENCODING.0 | PKCS_7_ASN_ENCODING.0,
            ),
            der,
        )
    };
    if context.is_null() {
        return false;
    }

    let mut chain_para = CERT_CHAIN_PARA {
        cbSize: size_of::<CERT_CHAIN_PARA>() as u32,
        ..Default::default()
    };
    let mut chain: *mut CERT_CHAIN_CONTEXT = std::ptr::null_mut();
    // SAFETY: context is live; out pointer valid.
    let built = unsafe {
        CertGetCertificateChain(
            None,
            context,
            None,
            None,
            &chain_para,
            0,
            None,
            &mut chain,
        )
    };
    let mut valid = false;
    if built.is_ok() && !chain.is_null() {
        let mut policy_para = CERT_CHAIN_POLICY_PARA {
            cbSize: size_of::<CERT_CHAIN_POLICY_PARA>() as u32,
            dwFlags: CERT_CHAIN_POLICY_FLAGS(0),
            pvExtraPolicyPara: std::ptr::null_mut(),
        };
        let mut policy_status = CERT_CHAIN_POLICY_STATUS {
            cbSize: size_of::<CERT_CHAIN_POLICY_STATUS>() as u32,
            ..Default::default()
        };
        // SAFETY: chain is live; policy structs are valid for the call.
        let verified = unsafe {
            CertVerifyCertificateChainPolicy(
                CERT_CHAIN_POLICY_BASE,
                chain,
                &mut policy_para,
                &mut policy_status,
            )
        };
        valid = verified.as_bool() && policy_status.dwError == 0;
        // SAFETY: chain was allocated by CertGetCertificateChain.
        unsafe { CertFreeCertificateChain(chain) };
    }
    let _ = &mut chain_para;
    // SAFETY: context was allocated by CertCreateCertificateContext.
    let _freed = unsafe { CertFreeCertificateContext(Some(context)) };
    valid
}

#[cfg(not(windows))]
fn read_certificate_windows(_path: &str) -> Option<Vec<u8>> {
    None
}

#[cfg(not(windows))]
fn verify_certificate_windows(_der: &[u8]) -> bool {
    false
}
