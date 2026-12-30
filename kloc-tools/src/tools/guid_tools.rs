//! Port of `Klocman.Tools.GuidTools` (C# `Tools/GuidTools.cs`).

use regex::Regex;
use std::sync::LazyLock;

/// .NET `Guid` is stored as the 16 canonical bytes. We model it as `[u8; 16]`
/// in .NET's mixed-endian `ToByteArray()` order (data1 LE, data2 LE, data3 LE,
/// data4 BE), matching `Guid.ToByteArray()`.
pub type GuidBytes = [u8; 16];

pub const EMPTY: GuidBytes = [0u8; 16];

static GUID_MATCH_REGEX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[A-Fa-f0-9]{32}$|^(\{|\()?[A-Fa-f0-9]{8}-([A-Fa-f0-9]{4}-){3}[A-Fa-f0-9]{12}(\}|\))?$|^(\{)?[0xA-Fa-f0-9]{3,10}(, {0,1}[0xA-Fa-f0-9]{3,6}){2}, {0,1}(\{)([0xA-Fa-f0-9]{3,4}, {0,1}){7}[0xA-Fa-f0-9]{3,4}(\})$")
    .unwrap_or_else(|e| panic!("guid regex: {e}"))
});

fn is_hex_byte(b: u8) -> bool {
    b.is_ascii_hexdigit()
}

/// Parse the layouts `.NET Guid(string)` accepts:
/// `N` (32 hex), `D` (8-4-4-4-12), `B` (`{D}`), `P` (`(D)`), and `X`
/// (`{0x...,0x...,0x...,{0x..,0x..,...}}`).
pub fn parse_guid(s: &str) -> Option<GuidBytes> {
    let t = s.trim();
    if t.is_empty() {
        return None;
    }
    let bytes = t.as_bytes();
    let inner: &str = if bytes.len() >= 2
        && ((bytes[0] == b'{' && bytes[bytes.len() - 1] == b'}')
            || (bytes[0] == b'(' && bytes[bytes.len() - 1] == b')'))
    {
        &t[1..t.len() - 1]
    } else {
        t
    };

    let hex: [u8; 32];
    let mut buf = [0u8; 32];
    if inner.len() == 32 && inner.bytes().all(|b| is_hex_byte(b)) {
        buf.copy_from_slice(inner.as_bytes());
    } else if inner.len() == 36 {
        let ib = inner.as_bytes();
        if ib[8] != b'-' || ib[13] != b'-' || ib[18] != b'-' || ib[23] != b'-' {
            return None;
        }
        let mut j = 0;
        for (i, &b) in ib.iter().enumerate() {
            if i == 8 || i == 13 || i == 18 || i == 23 {
                continue;
            }
            if !is_hex_byte(b) {
                return None;
            }
            buf[j] = b;
            j += 1;
        }
        if j != 32 {
            return None;
        }
    } else if inner.starts_with("0x") || inner.starts_with("0X") {
        // X format: {0xNNNNNNNN,0xNNNN,0xNNNN,{0xNN,0xNN,0xNN,0xNN,0xNN,0xNN,0xNN,0xNN}}
        let body = inner.trim_start_matches('{').trim_end_matches('}');
        let parts: Vec<&str> = body.split(',').map(|p| p.trim()).collect();
        if parts.len() != 11 {
            return None;
        }
        let mut values: [u32; 11] = [0; 11];
        for (i, part) in parts.iter().enumerate() {
            let p = part.trim_start_matches('{').trim_end_matches('}');
            let p = p
                .strip_prefix("0x")
                .or_else(|| p.strip_prefix("0X"))
                .unwrap_or(p);
            if p.is_empty() || p.len() > 8 || !p.bytes().all(|b| is_hex_byte(b)) {
                return None;
            }
            values[i] = u32::from_str_radix(p, 16).ok()?;
        }
        if values[1] > 0xFFFF || values[2] > 0xFFFF {
            return None;
        }
        let mut out = [0u8; 16];
        out[..4].copy_from_slice(&values[0].to_le_bytes());
        out[4..6].copy_from_slice(&(values[1] as u16).to_le_bytes());
        out[6..8].copy_from_slice(&(values[2] as u16).to_le_bytes());
        for i in 3..11 {
            if values[i] > 0xFF {
                return None;
            }
            out[8 + (i - 3)] = values[i] as u8;
        }
        return Some(out);
    } else {
        return None;
    }

    hex = buf;
    let mut out = [0u8; 16];
    // data1: 8 hex (big-endian text, little-endian bytes)
    for i in 0..4 {
        out[i] = u8::from_str_radix(std::str::from_utf8(&hex[i * 2..i * 2 + 2]).ok()?, 16).ok()?;
    }
    out[..4].reverse();
    // data2: 4 hex
    for i in 0..2 {
        out[4 + i] =
            u8::from_str_radix(std::str::from_utf8(&hex[8 + i * 2..10 + i * 2]).ok()?, 16).ok()?;
    }
    out[4..6].reverse();
    // data3: 4 hex
    for i in 0..2 {
        out[6 + i] =
            u8::from_str_radix(std::str::from_utf8(&hex[12 + i * 2..14 + i * 2]).ok()?, 16).ok()?;
    }
    out[6..8].reverse();
    // data4: 16 hex in order
    for i in 0..8 {
        out[8 + i] =
            u8::from_str_radix(std::str::from_utf8(&hex[16 + i * 2..18 + i * 2]).ok()?, 16).ok()?;
    }
    Some(out)
}

/// Format as the canonical `D` form `xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx`.
pub fn format_guid(g: &GuidBytes) -> String {
    let d1 = u32::from_le_bytes([g[0], g[1], g[2], g[3]]);
    let d2 = u16::from_le_bytes([g[4], g[5]]);
    let d3 = u16::from_le_bytes([g[6], g[7]]);
    format!(
        "{d1:08x}-{d2:04x}-{d3:04x}-{:02x}{:02x}-{}",
        g[8],
        g[9],
        g[10..]
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    )
}

/// `GuidTools.ExtractGuidFromString`.
pub fn extract_guid_from_string(source: &str) -> Result<GuidBytes, String> {
    let chars: Vec<char> = source.chars().collect();
    let brace_index = chars.iter().position(|&c| c == '{' || c == '(');
    let candidate: String = if let Some(bi) = brace_index {
        let ending = chars.iter().position(|&c| c == '}' || c == ')');
        let Some(ei) = ending else {
            return Err("Invalid brace format".to_string());
        };
        if ei < bi {
            // C# Substring with negative length throws ArgumentOutOfRangeException,
            // caught and wrapped like any other failure.
            return Err("Failed to parse the input".to_string());
        }
        chars[bi..=ei].iter().collect()
    } else {
        source.to_string()
    };
    parse_guid(&candidate).ok_or_else(|| "Failed to parse the input".to_string())
}

/// `GuidTools.GuidTryParse` — regex gate then parse.
pub fn guid_try_parse(s: &str) -> Option<GuidBytes> {
    if s.is_empty() || !GUID_MATCH_REGEX.is_match(s) {
        return None;
    }
    parse_guid(s)
}

/// `GuidTools.TryExtractGuid`.
pub fn try_extract_guid(source: &str) -> Option<GuidBytes> {
    if source.is_empty() {
        return None;
    }
    let chars: Vec<char> = source.chars().collect();
    let brace_index = chars.iter().position(|&c| c == '{' || c == '(');
    let candidate: String = if let Some(bi) = brace_index {
        let ending = chars.iter().position(|&c| c == '}' || c == ')');
        match ending {
            Some(ei) if ei > bi => chars[bi..=ei].iter().collect(),
            _ => chars[bi + 1..].iter().collect(),
        }
    } else {
        source.to_string()
    };
    guid_try_parse(&candidate)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_format_roundtrip() {
        let g = parse_guid("00112233-4455-6677-8899-aabbccddeeff").unwrap();
        assert_eq!(g, [0x33, 0x22, 0x11, 0x00, 0x55, 0x44, 0x77, 0x66, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff]);
        assert_eq!(
            format_guid(&g),
            "00112233-4455-6677-8899-aabbccddeeff"
        );
    }

    #[test]
    fn all_guid_formats() {
        let expected = parse_guid("00112233445566778899aabbccddeeff").unwrap();
        assert_eq!(parse_guid("{00112233-4455-6677-8899-aabbccddeeff}").unwrap(), expected);
        assert_eq!(parse_guid("(00112233-4455-6677-8899-aabbccddeeff)").unwrap(), expected);
        assert_eq!(
            parse_guid("{0x00112233,0x4455,0x6677,{0x88,0x99,0xaa,0xbb,0xcc,0xdd,0xee,0xff}}").unwrap(),
            expected
        );
        // Case-insensitive hex.
        assert_eq!(parse_guid("00112233445566778899AABBCCDDEEFF").unwrap(), expected);
    }

    #[test]
    fn rejects_garbage() {
        assert!(parse_guid("").is_none());
        assert!(parse_guid("not a guid").is_none());
        assert!(parse_guid("00112233-4455-6677-8899-aabbccddeef").is_none());
    }

    #[test]
    fn extract_from_string() {
        assert_eq!(
            extract_guid_from_string("some text {00112233-4455-6677-8899-aabbccddeeff} more").unwrap(),
            parse_guid("00112233-4455-6677-8899-aabbccddeeff").unwrap()
        );
        assert!(extract_guid_from_string("no guid here").is_err());
        assert!(extract_guid_from_string("{00112233-4455-6677-8899-aabbccddeeff").is_err());
        assert_eq!(
            format_guid(&extract_guid_from_string("00112233445566778899aabbccddeeff").unwrap()),
            "00112233-4455-6677-8899-aabbccddeeff"
        );
    }

    #[test]
    fn try_parse_and_extract() {
        let expected = parse_guid("00112233-4455-6677-8899-aabbccddeeff").unwrap();
        assert_eq!(guid_try_parse("00112233445566778899AABBCCDDEEFF"), Some(expected));
        assert_eq!(guid_try_parse("{00112233-4455-6677-8899-aabbccddeeff}"), Some(expected));
        assert_eq!(guid_try_parse("nope"), None);
        assert_eq!(guid_try_parse(""), None);
        assert_eq!(try_extract_guid("x{00112233-4455-6677-8899-aabbccddeeff}y"), Some(expected));
        assert_eq!(try_extract_guid("x{00112233-4455-6677-8899-aabbccddeeff"), Some(expected));
        assert_eq!(try_extract_guid(""), None);
        assert_eq!(try_extract_guid("plain"), None);
    }
}
