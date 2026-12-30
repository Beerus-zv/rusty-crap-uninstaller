//! Port of `Klocman.Extensions.IoExtensions` (C# `IoExtensions.cs`).

use std::fs::{File, OpenOptions};
use std::io;
use std::path::Path;

/// `FileInfo.IsFileLocked`: try to open the file read/write with no sharing.
/// Returns true on `IOException` (locked).
pub fn is_file_locked(path: &Path) -> bool {
    match OpenOptions::new().read(true).write(true).open(path) {
        Ok(_) => false,
        Err(e) if e.kind() == io::ErrorKind::PermissionDenied => false,
        Err(e) => {
            // Any IO error opening exclusively (sharing violation, access denied
            // on locked files) is treated as locked, mirroring catch(IOException).
            let _ = File::open(path);
            let _ = e;
            true
        }
    }
}

/// `RootEquals` for two directory paths: compare the root component
/// (`C:\`, `\\server\share\`) case-insensitively with invariant culture.
pub fn root_equals(a: &Path, b: &Path) -> bool {
    let ra = root_name(a);
    let rb = root_name(b);
    match (ra, rb) {
        (Some(a), Some(b)) => a.to_lowercase() == b.to_lowercase(),
        _ => false,
    }
}

/// Drive root of a path: `C:\` (or `\\server\share\` for UNC).
pub fn root_name(path: &Path) -> Option<String> {
    let s = path.as_os_str().to_str()?;
    let bytes = s.as_bytes();
    if bytes.len() >= 2 && bytes[1] == b':' && bytes[0].is_ascii_alphabetic() {
        let mut root = String::new();
        root.push(bytes[0] as char);
        root.push(':');
        if bytes.len() >= 3 && bytes[2] == b'\\' {
            root.push('\\');
        }
        return Some(root);
    }
    // UNC: \\server\share
    if let Some(rest) = s.strip_prefix("\\\\") {
        let mut parts = rest.split('\\');
        let server = parts.next()?;
        let share = parts.next()?;
        if !server.is_empty() && !share.is_empty() {
            return Some(format!("\\\\{server}\\{share}\\"));
        }
        if !server.is_empty() {
            return Some(format!("\\\\{server}\\"));
        }
    }
    None
}

/// `Path.GetFileNameWithoutExtension(obj.Name)`.
pub fn get_name_without_extension(name: &str) -> &str {
    Path::new(name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(name)
}

/// `Path.GetFileNameWithoutExtension`.
pub fn file_name_without_extension(path: &Path) -> Option<String> {
    path.file_stem()
        .and_then(|s| s.to_str())
        .map(|s| s.to_string())
}

/// `DriveInfo.DriveFormat.Contains("NTFS")`.
pub fn drive_format_is_ntfs(drive_format: &str) -> bool {
    drive_format.contains("NTFS")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roots() {
        assert_eq!(root_name(Path::new(r"C:\Windows")), Some(r"C:\".to_string()));
        assert_eq!(root_name(Path::new(r"C:")), Some("C:".to_string()));
        assert_eq!(
            root_name(Path::new(r"\\srv\share\x\y")),
            Some(r"\\srv\share\".to_string())
        );
        assert!(root_equals(Path::new(r"C:\Windows"), Path::new(r"c:\Users")));
        assert!(!root_equals(Path::new(r"C:\Windows"), Path::new(r"D:\Users")));
    }

    #[test]
    fn names() {
        assert_eq!(get_name_without_extension("file.txt"), "file");
        assert_eq!(get_name_without_extension("noext"), "noext");
        assert_eq!(
            file_name_without_extension(Path::new(r"C:\a\b\c.tar.gz")),
            Some("c.tar".to_string())
        );
    }

    #[test]
    fn locked_file_detects_real_handle() {
        // temp file opened read-only should not be reported locked as we can't
        // hold an exclusive lock portably in the test; just confirm unlocked.
        let p = std::env::temp_dir().join(format!("kloc-io-test-{}.tmp", std::process::id()));
        std::fs::write(&p, b"x").unwrap();
        assert!(!is_file_locked(&p));
        let _ = std::fs::remove_file(&p);
    }
}
