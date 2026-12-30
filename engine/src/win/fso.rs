//! Folder size walk equivalent to `Scripting.FileSystemObject.GetFolder().Size`:
//! total bytes of all regular files, hidden/system included. Directory
//! junctions and directory symlinks are followed (their target files count),
//! while file symlinks contribute nothing — matching FSO's observed tally on
//! NVIDIA's NvContainer layout (`plugins\LocalSystem\messagebus.conf`,
//! `NvMessageBusBroadcast.dll` are symlinks and not counted).
//!
//! A target reachable through two different paths is counted twice, like FSO;
//! only cycles on the active recursion path are cut (plus a depth cap).

use std::path::{Path, PathBuf};

const MAX_DEPTH: usize = 64;

/// Returns the total size in bytes of `path` and everything beneath it, or
/// `None` when the folder is missing or a directory cannot be enumerated.
pub fn folder_size_bytes(path: &str) -> Option<u64> {
    let root = Path::new(path);
    if !root.is_dir() {
        return None;
    }
    // Canonical paths are only resolved when a reparse point is met. A plain
    // directory tree cannot contain a cycle, so canonicalizing every directory
    // was pure overhead.
    let mut ancestors: Vec<PathBuf> = vec![root.to_path_buf()];
    walk(root, 0, &mut ancestors)
}

fn is_active_cycle(target_canon: &Path, ancestors: &[PathBuf]) -> bool {
    ancestors.iter().any(|ancestor| {
        std::fs::canonicalize(ancestor)
            .map(|canon| canon == target_canon)
            .unwrap_or(false)
    })
}

fn walk(dir: &Path, depth: usize, ancestors: &mut Vec<PathBuf>) -> Option<u64> {
    if depth > MAX_DEPTH {
        return Some(0);
    }
    let entries = std::fs::read_dir(dir).ok()?;
    let mut total: u64 = 0;
    for entry in entries {
        let entry = entry.ok()?;
        // On Windows `DirEntry::metadata` reuses the FindNextFile data, so
        // this avoids a second stat call per child.
        let link_meta = match entry.metadata() {
            Ok(m) => m,
            Err(_) => continue,
        };
        let is_reparse = link_meta.file_type().is_symlink();
        let (is_dir, len) = if is_reparse {
            // Follow reparse points to learn the target kind. File symlinks
            // contribute zero, directory junctions/symlinks are traversed.
            match std::fs::metadata(entry.path()) {
                Ok(target_meta) => (target_meta.is_dir(), 0),
                Err(_) => continue,
            }
        } else {
            (link_meta.is_dir(), link_meta.len())
        };
        if is_dir {
            let entry_path = entry.path();
            if is_reparse {
                let canon = match std::fs::canonicalize(&entry_path) {
                    Ok(c) => c,
                    Err(_) => continue,
                };
                if is_active_cycle(&canon, ancestors) {
                    continue;
                }
            }
            ancestors.push(entry_path.clone());
            if let Some(sub) = walk(&entry_path, depth + 1, ancestors) {
                total = total.saturating_add(sub);
            }
            ancestors.pop();
        } else {
            total = total.saturating_add(len);
        }
    }
    Some(total)
}
