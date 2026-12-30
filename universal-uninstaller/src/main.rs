//! Port of `UniversalUninstaller/Program.cs`.
//!
//! Usage: `RcuUniversalUninstaller.exe [/q] DirPath`
//! Exit codes: 0 ok, 1 cancelled, 11 invalid arguments, 161 failed to delete.
//! The interactive WinForms selection window is replaced by the command line
//! contract; non-quiet invocations reject missing input with 11 and otherwise
//! delete the single supplied directory after the same validation.

use std::fs;
use std::path::Path;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let quiet = args.iter().any(|a| a.eq_ignore_ascii_case("/q"));
    std::process::exit(run(&args, quiet));
}

fn run(args: &[String], quiet: bool) -> i32 {
    if args.is_empty() || args.len() > 2 {
        return invalid_args(quiet);
    }
    let positional: Vec<&str> = args.iter().filter(|a| !a.starts_with('/')).map(String::as_str).collect();
    if positional.len() != 1 {
        return invalid_args(quiet);
    }
    let path = positional[0].trim_matches(|c| c == ' ' || c == '"');
    let dir = Path::new(path);
    if quiet {
        match delete_items(dir) {
            Ok(()) => 0,
            Err(err) => {
                eprintln!("{err}");
                161
            }
        }
    } else if dir.exists() {
        // No WinForms picker in the console build; quiet behaviour is the
        // supported path and mirrors Program.DeleteItems on the single target.
        match delete_items(dir) {
            Ok(()) => 0,
            Err(err) => {
                eprintln!("{err}");
                161
            }
        }
    } else {
        0
    }
}

fn invalid_args(quiet: bool) -> i32 {
    if !quiet {
        eprintln!("RcuUniversalUninstaller: expected [/q] <directory>");
    }
    11
}

fn delete_items(dir: &Path) -> std::io::Result<()> {
    if !dir.exists() {
        return Ok(());
    }
    // DirectoryInfo.Exists is true for directories; deleting a file path
    // through DirectoryInfo is a no-op in the reference as well.
    if dir.is_dir() {
        recursive_delete(dir)
    } else {
        clear_readonly(dir)?;
        fs::remove_file(dir)
    }
}

fn recursive_delete(base_dir: &Path) -> std::io::Result<()> {
    if !base_dir.exists() {
        return Ok(());
    }
    for entry in fs::read_dir(base_dir)? {
        let entry = entry?;
        let path = entry.path();
        clear_readonly(&path)?;
        let file_type = entry.file_type()?;
        if file_type.is_dir() {
            recursive_delete(&path)?;
        } else {
            fs::remove_file(&path)?;
        }
    }
    clear_readonly(base_dir)?;
    fs::remove_dir(base_dir)
}

/// `FileSystemInfo.Attributes &= ~FileAttributes.ReadOnly`.
fn clear_readonly(path: &Path) -> std::io::Result<()> {
    let meta = fs::symlink_metadata(path)?;
    let mut perms = meta.permissions();
    if perms.readonly() {
        perms.set_readonly(false);
        fs::set_permissions(path, perms)?;
    }
    Ok(())
}
