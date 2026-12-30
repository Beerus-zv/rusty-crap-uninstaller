//! Port of `Functions/Tools/LocalizedX509Certificate.cs`.

use crate::x509::{parse_certificate_details, CertificateDetails};

/// Localised property names in declaration order of
/// `LocalizedX509Certificate2` (reflection order is metadata order).
pub const PROPERTY_NAMES: &[(&str, &str)] = &[
    ("Archived", "Archived"),
    ("Extensions", "Extensions"),
    ("FriendlyName", "Friendly Name"),
    ("HasPrivateKey", "Has Private Key"),
    ("Issuer", "Issuer"),
    ("IssuerName", "Issuer Name"),
    ("NotAfter", "Not After"),
    ("NotBefore", "Not Before"),
    ("PrivateKey", "Private Key"),
    ("PublicKey", "Public Key"),
    ("RawData", "Raw Data"),
    ("SerialNumber", "Serial Number"),
    ("SignatureAlgorithm", "Signature Algorithm"),
    ("Subject", "Subject"),
    ("SubjectName", "Subject Name"),
    ("Thumbprint", "Thumbprint"),
    ("Version", "Version"),
];

/// Localised view over raw DER certificate bytes.
#[derive(Debug, Clone)]
pub struct LocalizedX509Certificate2 {
    details: Option<CertificateDetails>,
}

impl LocalizedX509Certificate2 {
    pub fn new(der: &[u8]) -> Self {
        Self {
            details: parse_certificate_details(der),
        }
    }

    /// Raw property rows in declaration order, mirroring the reflection loop
    /// in `AppPropertiesGatherer.ExtractCertificateInfo`. Values that the
    /// property reader would return as null are `None`.
    pub fn property_rows(&self) -> Vec<(String, Option<String>)> {
        let Some(d) = &self.details else {
            return PROPERTY_NAMES
                .iter()
                .map(|(_name, label)| ((*label).to_string(), None))
                .collect();
        };
        let bool_text = |b: bool| b.to_string();
        let rows = vec![
            ("Archived".to_string(), Some(bool_text(d.archived))),
            ("Extensions".to_string(), Some(d.extensions.clone())),
            ("FriendlyName".to_string(), Some(d.friendly_name.clone())),
            ("HasPrivateKey".to_string(), Some(bool_text(d.has_private_key))),
            ("Issuer".to_string(), Some(d.issuer.clone())),
            ("IssuerName".to_string(), Some(d.issuer_name.clone())),
            (
                "NotAfter".to_string(),
                Some(d.not_after.format_iso_date()),
            ),
            (
                "NotBefore".to_string(),
                Some(d.not_before.format_iso_date()),
            ),
            ("PrivateKey".to_string(), d.private_key.clone()),
            ("PublicKey".to_string(), Some(d.public_key.clone())),
            ("RawData".to_string(), Some(d.raw_data.clone())),
            ("SerialNumber".to_string(), Some(d.serial_number.clone())),
            (
                "SignatureAlgorithm".to_string(),
                Some(d.signature_algorithm.clone()),
            ),
            ("Subject".to_string(), Some(d.subject.clone())),
            ("SubjectName".to_string(), Some(d.subject_name.clone())),
            ("Thumbprint".to_string(), Some(d.thumbprint.clone())),
            ("Version".to_string(), Some(d.version.to_string())),
        ];
        PROPERTY_NAMES
            .iter()
            .map(|(prop, label)| {
                let value = rows
                    .iter()
                    .find(|(p, _)| p == prop)
                    .and_then(|(_, v)| v.clone());
                ((*label).to_string(), value)
            })
            .collect()
    }
}
