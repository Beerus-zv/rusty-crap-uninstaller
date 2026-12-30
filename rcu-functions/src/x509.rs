//! Minimal DER X.509 reader backing `LocalizedX509Certificate2`. Mirrors the
//! fields .NET exposes on `X509Certificate2` for certificates loaded from the
//! uninstaller disk/registry sources.

use app_model::date_time::DateTimeValue;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CertificateDetails {
    pub archived: bool,
    pub extensions: String,
    pub friendly_name: String,
    pub has_private_key: bool,
    pub issuer: String,
    pub issuer_name: String,
    pub not_after: DateTimeValue,
    pub not_before: DateTimeValue,
    pub private_key: Option<String>,
    pub public_key: String,
    pub raw_data: String,
    pub serial_number: String,
    pub signature_algorithm: String,
    pub subject: String,
    pub subject_name: String,
    pub thumbprint: String,
    pub version: i32,
}

struct Der<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Der<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    fn peek_tag(&self) -> Option<u8> {
        self.data.get(self.pos).copied()
    }

    fn read_tlv(&mut self) -> Option<(u8, &'a [u8])> {
        let tag = *self.data.get(self.pos)?;
        self.pos += 1;
        let first = *self.data.get(self.pos)?;
        self.pos += 1;
        let len = if first & 0x80 == 0 {
            first as usize
        } else {
            let count = (first & 0x7f) as usize;
            if count == 0 || count > 4 {
                return None;
            }
            let mut value = 0usize;
            for _ in 0..count {
                value = (value << 8) | *self.data.get(self.pos)? as usize;
                self.pos += 1;
            }
            value
        };
        let end = self.pos.checked_add(len)?;
        if end > self.data.len() {
            return None;
        }
        let content = &self.data[self.pos..end];
        self.pos = end;
        Some((tag, content))
    }

    fn read_expected(&mut self, tag: u8) -> Option<&'a [u8]> {
        let (actual, content) = self.read_tlv()?;
        if actual == tag {
            Some(content)
        } else {
            None
        }
    }
}

fn decode_oid(content: &[u8]) -> Option<String> {
    let first = *content.first()?;
    let mut parts: Vec<u64> = Vec::new();
    if first < 40 {
        parts.push(0);
        parts.push(first as u64);
    } else if first < 80 {
        parts.push(1);
        parts.push((first - 40) as u64);
    } else {
        parts.push(2);
        parts.push((first - 80) as u64);
    }
    let mut value: u64 = 0;
    let mut started = false;
    for &b in &content[1..] {
        value = value.checked_shl(7)? | (b & 0x7f) as u64;
        started = true;
        if b & 0x80 == 0 {
            parts.push(value);
            value = 0;
            started = false;
        }
    }
    if started {
        return None;
    }
    Some(
        parts
            .iter()
            .map(|p| p.to_string())
            .collect::<Vec<_>>()
            .join("."),
    )
}

fn decode_string(tag: u8, content: &[u8]) -> String {
    match tag {
        30 => {
            // BMPString: UTF-16BE
            let units: Vec<u16> = content
                .chunks_exact(2)
                .map(|c| u16::from_be_bytes([c[0], c[1]]))
                .collect();
            String::from_utf16_lossy(&units)
        }
        28 => {
            // UniversalString: UTF-32BE
            let chars: Vec<char> = content
                .chunks_exact(4)
                .filter_map(|c| char::from_u32(u32::from_be_bytes([c[0], c[1], c[2], c[3]])))
                .collect();
            chars.into_iter().collect()
        }
        12 => String::from_utf8_lossy(content).into_owned(),
        18 | 19 | 20 | 22 | 26 => content.iter().map(|&b| b as char).collect(),
        _ => String::from_utf8_lossy(content).into_owned(),
    }
}

fn oid_short_name(oid: &str) -> &str {
    match oid {
        "2.5.4.3" => "CN",
        "2.5.4.6" => "C",
        "2.5.4.7" => "L",
        "2.5.4.8" => "S",
        "2.5.4.10" => "O",
        "2.5.4.11" => "OU",
        "2.5.4.5" => "SERIALNUMBER",
        "2.5.4.4" => "SN",
        "2.5.4.42" => "GN",
        "2.5.4.12" => "T",
        "2.5.4.43" => "INITIALS",
        "2.5.4.9" => "STREET",
        "1.2.840.113549.1.9.1" => "E",
        "0.9.2342.19200300.100.1.25" => "DC",
        "0.9.2342.19200300.100.1.1" => "UID",
        other => other,
    }
}

/// Decode a `Name` (SEQUENCE OF SET OF SEQUENCE { OID, value }) into .NET's
/// `X500DistinguishedName.Name` shape (most specific RDN first, ", " joined).
fn decode_name(name_der: &[u8]) -> Option<String> {
    let mut outer = Der::new(name_der);
    let seq = outer.read_expected(0x30)?;
    let mut seq_reader = Der::new(seq);
    let mut rdns: Vec<String> = Vec::new();
    while let Some((tag, set_content)) = seq_reader.read_tlv() {
        if tag != 0x31 {
            break;
        }
        let mut set_reader = Der::new(set_content);
        if let Some((0x30, atv)) = set_reader.read_tlv() {
            let mut atv_reader = Der::new(atv);
            let oid_content = atv_reader.read_expected(0x06)?;
            let oid = decode_oid(oid_content)?;
            let (value_tag, value_content) = atv_reader.read_tlv()?;
            let value = decode_string(value_tag, value_content);
            rdns.push(format!("{}={}", oid_short_name(&oid), value));
        }
    }
    rdns.reverse();
    Some(rdns.join(", "))
}

fn parse_time(tag: u8, content: &[u8]) -> Option<DateTimeValue> {
    let text = std::str::from_utf8(content).ok()?;
    let text = text.trim_end_matches('Z');
    let (year, rest): (i32, &str) = match tag {
        0x17 => {
            if text.len() < 12 {
                return None;
            }
            let yy: i32 = text.get(0..2)?.parse().ok()?;
            let year = if yy >= 50 { 1900 + yy } else { 2000 + yy };
            (year, text.get(2..)?)
        }
        0x18 => {
            if text.len() < 14 {
                return None;
            }
            let year: i32 = text.get(0..4)?.parse().ok()?;
            (year, text.get(4..)?)
        }
        _ => return None,
    };
    let month: u32 = rest.get(0..2)?.parse().ok()?;
    let day: u32 = rest.get(2..4)?.parse().ok()?;
    let hour: u32 = rest.get(4..6)?.parse().ok()?;
    let minute: u32 = rest.get(6..8)?.parse().ok()?;
    let second: u32 = rest.get(8..10)?.parse().ok()?;
    Some(DateTimeValue::new(year, month, day, hour, minute, second))
}

fn integer_value(content: &[u8]) -> i64 {
    let mut value: i64 = if content.first().map(|b| b & 0x80 != 0).unwrap_or(false) {
        -1
    } else {
        0
    };
    for &b in content {
        value = (value << 8) | b as i64;
    }
    value
}

fn signature_algorithm_name(oid: &str) -> &str {
    match oid {
        "1.2.840.113549.1.1.5" => "sha1RSA",
        "1.2.840.113549.1.1.11" => "sha256RSA",
        "1.2.840.113549.1.1.12" => "sha384RSA",
        "1.2.840.113549.1.1.13" => "sha512RSA",
        "1.2.840.113549.1.1.4" => "md5RSA",
        "1.2.840.113549.1.1.2" => "md2RSA",
        "1.2.840.113549.1.1.14" => "sha224RSA",
        "1.2.840.10045.4.1" => "sha1ECDSA",
        "1.2.840.10045.4.3.2" => "sha256ECDSA",
        "1.2.840.10045.4.3.3" => "sha384ECDSA",
        "1.2.840.10045.4.3.4" => "sha512ECDSA",
        other => other,
    }
}

fn extension_friendly_name(oid: &str) -> &str {
    match oid {
        "2.5.29.14" => "Subject Key Identifier",
        "2.5.29.15" => "Key Usage",
        "2.5.29.16" => "Private Key Usage Period",
        "2.5.29.17" => "Subject Alternative Name",
        "2.5.29.18" => "Issuer Alternative Name",
        "2.5.29.19" => "Basic Constraints",
        "2.5.29.30" => "Name Constraints",
        "2.5.29.31" => "CRL Distribution Points",
        "2.5.29.32" => "Certificate Policies",
        "2.5.29.33" => "Policy Mappings",
        "2.5.29.35" => "Authority Key Identifier",
        "2.5.29.36" => "Policy Constraints",
        "2.5.29.37" => "Enhanced Key Usage",
        "2.5.29.46" => "Freshest CRL",
        "1.3.6.1.5.5.7.1.1" => "Authority Information Access",
        "1.3.6.1.5.5.7.1.11" => "Subject Information Access",
        "1.3.6.1.5.5.7.3.1" => "Server Authentication",
        "1.3.6.1.5.5.7.3.2" => "Client Authentication",
        "1.3.6.1.5.5.7.3.3" => "Code Signing",
        "1.3.6.1.5.5.7.3.4" => "Secure Email",
        "1.3.6.1.5.5.7.3.8" => "Time Stamping",
        other => other,
    }
}

fn decode_algorithm_oid(alg_der: &[u8]) -> Option<String> {
    let mut reader = Der::new(alg_der);
    let seq = reader.read_expected(0x30)?;
    let mut inner = Der::new(seq);
    let oid = inner.read_expected(0x06)?;
    decode_oid(oid)
}

fn decode_extensions(ext_der: &[u8]) -> Vec<String> {
    let mut out = Vec::new();
    let mut reader = Der::new(ext_der);
    let Some(seq) = reader.read_expected(0x30) else {
        return out;
    };
    let mut inner = Der::new(seq);
    while let Some((tag, content)) = inner.read_tlv() {
        if tag != 0x30 {
            break;
        }
        let mut ext = Der::new(content);
        if let Some(oid_bytes) = ext.read_expected(0x06) {
            if let Some(oid) = decode_oid(oid_bytes) {
                let name = extension_friendly_name(&oid);
                if !out.iter().any(|x| x == name) {
                    out.push(name.to_string());
                }
            }
        }
    }
    out
}

/// Parses DER certificate bytes into the fields used by the properties window.
pub fn parse_certificate_details(der: &[u8]) -> Option<CertificateDetails> {
    let mut root = Der::new(der);
    let cert = root.read_expected(0x30)?;
    let mut cert_reader = Der::new(cert);
    let tbs = cert_reader.read_expected(0x30)?;
    let sig_alg = cert_reader.read_expected(0x30)?;
    let _sig_value = cert_reader.read_expected(0x03)?;

    let signature_oid = decode_algorithm_oid(sig_alg).unwrap_or_default();

    let mut tbs_reader = Der::new(tbs);
    let mut version = 1i32;
    let mut tag = tbs_reader.peek_tag()?;
    if tag == 0xA0 {
        let (_, explicit) = tbs_reader.read_tlv()?;
        let mut inner = Der::new(explicit);
        if let Some(int_content) = inner.read_expected(0x02) {
            version = integer_value(int_content) as i32 + 1;
        }
        tag = tbs_reader.peek_tag().unwrap_or(0);
    }
    let _ = tag;
    let serial = tbs_reader.read_expected(0x02)?;
    let _tbs_sig_alg = tbs_reader.read_expected(0x30)?;
    let issuer_der = tbs_reader.read_expected(0x30)?;
    let validity = tbs_reader.read_expected(0x30)?;
    let subject_der = tbs_reader.read_expected(0x30)?;
    let spki = tbs_reader.read_expected(0x30)?;

    let mut validity_reader = Der::new(validity);
    let (nb_tag, nb_content) = validity_reader.read_tlv()?;
    let not_before = parse_time(nb_tag, nb_content)?;
    let (na_tag, na_content) = validity_reader.read_tlv()?;
    let not_after = parse_time(na_tag, na_content)?;

    let mut spki_reader = Der::new(spki);
    let spki_alg = spki_reader.read_expected(0x30)?;
    let public_oid = decode_algorithm_oid(spki_alg).unwrap_or_default();

    let mut extensions: Vec<String> = Vec::new();
    // Optional issuerUniqueID [1], subjectUniqueID [2], extensions [3]
    while let Some((tag, content)) = tbs_reader.read_tlv() {
        if tag == 0xA3 {
            let mut inner = Der::new(content);
            if let Some(ext_seq) = inner.read_expected(0x30) {
                extensions = decode_extensions(ext_seq);
            }
        }
    }

    let issuer = decode_name(issuer_der)?;
    let subject = decode_name(subject_der)?;

    let serial_clean: &[u8] = if serial.len() > 1 && serial[0] == 0 {
        &serial[1..]
    } else {
        serial
    };
    let serial_number: String = serial_clean.iter().map(|b| format!("{b:02X}")).collect();

    let thumbprint = sha1(der).iter().map(|b| format!("{b:02X}")).collect::<String>();
    let raw_data: String = der.iter().map(|b| format!("{b:02X}")).collect();

    let public_key = match public_oid.as_str() {
        "1.2.840.113549.1.1.1" => "http://www.w3.org/2001/04/xmldsig-more#rsa-sha256".to_string(),
        "1.2.840.10045.2.1" => "http://www.w3.org/2001/04/xmldsig-more#ecdsa-sha256".to_string(),
        other => other.to_string(),
    };

    Some(CertificateDetails {
        archived: false,
        extensions: extensions.join(", "),
        friendly_name: String::new(),
        has_private_key: false,
        issuer: issuer.clone(),
        issuer_name: issuer,
        not_after,
        not_before,
        private_key: None,
        public_key,
        raw_data,
        serial_number,
        signature_algorithm: signature_algorithm_name(&signature_oid).to_string(),
        subject: subject.clone(),
        subject_name: subject,
        thumbprint,
        version,
    })
}

/// SHA-1 (FIPS 180-1), used for `X509Certificate2.Thumbprint`.
pub fn sha1(input: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0];
    let bit_len = (input.len() as u64).wrapping_mul(8);
    let mut msg = input.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 80];
        for (i, word) in chunk.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let (mut a, mut b, mut c, mut d, mut e) = (h[0], h[1], h[2], h[3], h[4]);
        for (i, &word) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | (!b & d), 0x5A827999u32),
                20..=39 => (b ^ c ^ d, 0x6ED9EBA1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1BBCDC),
                _ => (b ^ c ^ d, 0xCA62C1D6),
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(word);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
    }
    let mut out = [0u8; 20];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha1_known_vectors() {
        let hex = |d: [u8; 20]| d.iter().map(|b| format!("{b:02x}")).collect::<String>();
        assert_eq!(hex(sha1(b"")), "da39a3ee5e6b4b0d3255bfef95601890afd80709");
        assert_eq!(hex(sha1(b"abc")), "a9993e364706816aba3e25717850c26c9cd0d89d");
    }

    #[test]
    fn oid_decodes() {
        assert_eq!(decode_oid(&[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x0b]).as_deref(), Some("1.2.840.113549.1.1.11"));
        assert_eq!(decode_oid(&[0x55, 0x04, 0x03]).as_deref(), Some("2.5.4.3"));
    }
}
