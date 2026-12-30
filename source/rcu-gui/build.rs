use std::path::{Path, PathBuf};
use std::process::Command;

// Standard Windows SDK resource compiler; RC env var overrides discovery.
fn find_rc() -> Option<PathBuf> {
    if let Ok(rc) = std::env::var("RC") {
        let p = PathBuf::from(rc);
        if p.is_file() {
            return Some(p);
        }
    }
    let kits = std::env::var_os("ProgramFiles(x86)").or_else(|| std::env::var_os("ProgramFiles"))?;
    let bin = PathBuf::from(kits)
        .join("Windows Kits")
        .join("10")
        .join("bin");
    let mut versions: Vec<PathBuf> = std::fs::read_dir(&bin)
        .ok()?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.join("x64").join("rc.exe").is_file())
        .collect();
    versions.sort();
    versions.pop().map(|p| p.join("x64").join("rc.exe"))
}

// Compiles the icon resource and links it into the binary. A missing rc.exe is
// not fatal: the GUI still runs, just without an embedded executable icon.
fn embed_icon(manifest_dir: &Path, out_dir: &Path) {
    let ico = manifest_dir.join("assets").join("rcu-app.ico");
    println!("cargo:rerun-if-changed=assets/rcu-app.ico");
    let Some(rc) = find_rc() else {
        println!("cargo:warning=rc.exe not found; executable icon will not be embedded");
        return;
    };
    let rc_path = out_dir.join("rcu-app.rc");
    let res_path = out_dir.join("rcu-app.res");
    let ico_escaped = ico.display().to_string().replace('\\', "\\\\");
    let script = format!("1 ICON \"{ico_escaped}\"\n");
    if std::fs::write(&rc_path, script).is_err() {
        println!("cargo:warning=could not write rcu-app.rc; executable icon will not be embedded");
        return;
    }
    let status = Command::new(&rc)
        .arg("/nologo")
        .arg("/fo")
        .arg(&res_path)
        .arg(&rc_path)
        .status();
    match status {
        Ok(s) if s.success() => {
            println!("cargo:rustc-link-arg-bins={}", res_path.display());
        }
        _ => {
            println!("cargo:warning=rc.exe failed; executable icon will not be embedded");
        }
    }
}

fn main() {
    println!("cargo:rerun-if-changed=app.manifest");
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    embed_icon(&manifest_dir, &out_dir);
    // Release builds match the original WinForms app (requireAdministrator), so
    // the installed exe can write its settings next to itself in Program Files.
    // Debug/test binaries stay asInvoker so `cargo test` can launch them.
    if std::env::var("PROFILE").as_deref() != Ok("release") {
        return;
    }
    let manifest = manifest_dir.join("app.manifest");
    println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
    println!(
        "cargo:rustc-link-arg-bins=/MANIFESTINPUT:{}",
        manifest.display()
    );
    println!(
        "cargo:rustc-link-arg-bins=/MANIFESTUAC:level='requireAdministrator' uiAccess='false'"
    );
}
