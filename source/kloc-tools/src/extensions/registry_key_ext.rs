//! Port of `Klocman.Extensions.RegistryKeyExtensions` (C# `RegistryKeyExtensions.cs`).

/// `GetKeyName`: part of the registry key path after the last backslash.
pub fn get_key_name(full_name: &str) -> String {
    match full_name.rfind('\\') {
        Some(idx) => full_name[idx + 1..].to_string(),
        None => full_name.to_string(),
    }
}

/// `GetStringSafe`: cut at the first NUL then normalize (matching the C#).
/// Noncharacters are replaced with '?' via `safe_normalize(FormC)`.
pub fn get_string_safe_from_str(v: Option<&str>) -> Option<String> {
    let v = v?;
    if v.is_empty() {
        return Some(String::new());
    }
    let v = match v.find('\0') {
        Some(idx) => &v[..idx],
        None => v,
    };
    Some(crate::extensions::string_ext::safe_normalize(
        v,
        crate::extensions::string_ext::NormalizationForm::FormC,
    )
    .unwrap_or_else(|_| v.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_names() {
        assert_eq!(get_key_name(r"HKEY_CURRENT_USER\Software\App"), "App");
        assert_eq!(get_key_name("App"), "App");
        assert_eq!(get_key_name(r"HKLM\"), "");
    }

    #[test]
    fn string_safe() {
        assert_eq!(get_string_safe_from_str(None), None);
        assert_eq!(
            get_string_safe_from_str(Some("abc\0def")),
            Some("abc".to_string())
        );
        assert_eq!(
            get_string_safe_from_str(Some("ok")),
            Some("ok".to_string())
        );
        assert_eq!(
            get_string_safe_from_str(Some("")),
            Some(String::new())
        );
    }
}
