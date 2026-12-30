//! String-level ports of the .NET `Path` helpers used by `AppManager`.
//!
//! `Path.Combine` and `Path.ChangeExtension` do not normalise their inputs and
//! their returned strings are printed to the helper console, so they are
//! reproduced from the .NET reference source rather than delegated to
//! `std::path` (which normalises differently).

/// Mirrors `Path.IsPathRooted` on Windows.
pub fn is_path_rooted(path: &str) -> bool {
    let mut chars = path.chars();
    match chars.next() {
        Some('\\') | Some('/') => true,
        Some(_) => matches!(chars.next(), Some(':')),
        None => false,
    }
}

/// Mirrors `Path.Combine(string, string)` on Windows.
pub fn combine(path1: &str, path2: &str) -> String {
    if path2.is_empty() {
        return path1.to_string();
    }
    if is_path_rooted(path2) {
        return path2.to_string();
    }
    if path1.is_empty() {
        return path2.to_string();
    }
    match path1.chars().last() {
        Some('\\') | Some('/') | Some(':') => format!("{path1}{path2}"),
        _ => format!("{path1}\\{path2}"),
    }
}

/// Mirrors `Path.ChangeExtension(string, string)`.
pub fn change_extension(path: &str, extension: &str) -> String {
    let extension = if extension.is_empty() || extension.starts_with('.') {
        extension.to_string()
    } else {
        format!(".{extension}")
    };

    let mut length = path.len();
    for (i, ch) in path.char_indices().rev() {
        if ch == '.' {
            // A trailing dot is kept; .NET only trims an existing extension.
            if i != path.len() - 1 {
                length = i;
            }
            break;
        }
        if ch == '\\' || ch == '/' || ch == ':' {
            break;
        }
    }

    let mut result = path[..length].to_string();
    if !extension.is_empty() {
        if !extension.starts_with('.') {
            result.push('.');
        }
        result.push_str(&extension);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combine_matches_dotnet_shapes() {
        assert_eq!(combine(r"C:\app", "Assets\\Logo.png"), r"C:\app\Assets\Logo.png");
        assert_eq!(combine(r"C:\app\", "Assets\\Logo.png"), r"C:\app\Assets\Logo.png");
        assert_eq!(combine("C:", "file"), "C:file");
        assert_eq!(combine(r"C:\app", r"D:\other"), r"D:\other");
        assert_eq!(combine(r"C:\app", "/rooted"), "/rooted");
        assert_eq!(combine("", "file"), "file");
        assert_eq!(combine(r"C:\app", ""), r"C:\app");
    }

    #[test]
    fn change_extension_matches_dotnet_shapes() {
        assert_eq!(
            change_extension(r"C:\app\Assets\Logo.png", "scale-100.png"),
            r"C:\app\Assets\Logo.scale-100.png"
        );
        assert_eq!(
            change_extension(r"C:\app\Assets\Logo", "scale-100.png"),
            r"C:\app\Assets\Logo.scale-100.png"
        );
        assert_eq!(
            change_extension(r"C:\app\dir.name\Logo", "scale-100.png"),
            r"C:\app\dir.name\Logo.scale-100.png"
        );
        assert_eq!(
            change_extension(r"C:\app\Logo.", "scale-100.png"),
            r"C:\app\Logo..scale-100.png"
        );
    }
}
