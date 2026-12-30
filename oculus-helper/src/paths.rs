//! String-level port of .NET `Path.Combine` on Windows, matching
//! `store-app-helper::paths` (kept local because each helper is its own binary).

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combine_matches_dotnet_shapes() {
        assert_eq!(combine(r"C:\app", "Software"), r"C:\app\Software");
        assert_eq!(combine(r"C:\app\", "Software"), r"C:\app\Software");
        assert_eq!(combine("C:", "file"), "C:file");
        assert_eq!(combine(r"C:\app", r"D:\other"), r"D:\other");
        assert_eq!(combine("", "file"), "file");
        assert_eq!(combine(r"C:\app", ""), r"C:\app");
    }
}
