//! Port of `CertificateGetter.cs` (static helper, not an `IMissingInfoAdder`).

use app_model::entry::ApplicationUninstallerEntry;
use app_model::uninstaller_type::UninstallerType;
use kloc_tools::io::msi_tools;

use crate::win::certificate::read_certificate_from_file;

/// `CertificateGetter.TryGetCertificate(entry)`: returns the DER certificate
/// bytes, or `None` when the entry is invalid or no certificate is found.
pub fn try_get_certificate(entry: &ApplicationUninstallerEntry) -> Option<Vec<u8>> {
    if !entry.is_valid {
        return None;
    }

    if let Some(sorted) = &entry.sorted_executables {
        if let Some(cert) = try_extract_certificate_helper(sorted) {
            return Some(cert);
        }
    }

    // Check executables before this because signatures in MSI store are
    // modified and won't verify.
    if entry.uninstaller_kind == UninstallerType::Msiexec {
        if let Some(cert) = msi_tools::get_certificate(&entry.bundle_provider_key) {
            return Some(cert);
        }
    }

    if let Some(full) = entry.uninstaller_full_filename() {
        if !full.is_empty() {
            return read_certificate_from_file(full);
        }
    }

    None
}

fn try_extract_certificate_helper(file_names: &[String]) -> Option<Vec<u8>> {
    for candidate in file_names.iter().take(2) {
        if let Some(cert) = read_certificate_from_file(candidate) {
            return Some(cert);
        }
    }
    None
}
