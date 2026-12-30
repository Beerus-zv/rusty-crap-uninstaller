//! Port of `FastSizeGenerator.cs`.
//!
//! The static constructor tests Everything's `es.exe` against the assembly
//! directory; the result is cached in a `OnceLock` for the process lifetime.
//! If Everything is unavailable the FSO folder-size walk is used and the size
//! is stored in KB (`new FileSize(bytes / 1024)` takes KB directly).

use std::collections::HashMap;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use app_model::config::UninstallToolsGlobalConfig;
use app_model::entry::ApplicationUninstallerEntry;
use kloc_tools::io::file_size::FileSize;

use super::util::full_path;
use super::{IMissingInfoAdder, InfoAdderPriority};
use crate::win::fso::folder_size_bytes;

struct EverythingState {
    available: AtomicBool,
}

static EVERYTHING: OnceLock<EverythingState> = OnceLock::new();

/// Per-scan memoization of the fallback folder walk. Several entries can
/// share one `InstallLocation`; clearing at scan start keeps results fresh
/// across rescans in the same process.
fn folder_size_cache() -> &'static Mutex<HashMap<String, u64>> {
    static CACHE: OnceLock<Mutex<HashMap<String, u64>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn clear_size_cache() {
    folder_size_cache()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clear();
}

fn cached_folder_size_bytes(path: &str) -> Option<u64> {
    let key = path.trim_end_matches(['\\', '/']).to_lowercase();
    if let Some(size) = folder_size_cache()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&key)
    {
        return Some(*size);
    }
    let size = folder_size_bytes(path)?;
    folder_size_cache()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(key, size);
    Some(size)
}

fn everything_state() -> &'static EverythingState {
    EVERYTHING.get_or_init(|| {
        let state = EverythingState {
            available: AtomicBool::new(false),
        };
        let ok = match ev_get_size(UninstallToolsGlobalConfig::assembly_location()) {
            Ok(size) => size.get_kb_size(false) != 0,
            Err(_) => false,
        };
        state.available.store(ok, Ordering::SeqCst);
        state
    })
}

pub struct FastSizeGenerator;

impl Default for FastSizeGenerator {
    fn default() -> Self {
        Self::new()
    }
}

impl FastSizeGenerator {
    /// Triggers the static-constructor equivalent once.
    pub fn new() -> Self {
        let _ = everything_state();
        Self
    }
}

impl IMissingInfoAdder for FastSizeGenerator {
    fn add_missing_information(&self, target: &mut ApplicationUninstallerEntry) {
        let install_location = match target.install_location() {
            Some(v) if Path::new(v).is_dir() => v.to_string(),
            _ => return,
        };
        if UninstallToolsGlobalConfig::is_system_directory(&install_location) {
            return;
        }

        let state = everything_state();
        if state.available.load(Ordering::SeqCst) {
            match ev_get_size(&install_location) {
                Ok(size) => {
                    target.estimated_size = size;
                    return;
                }
                Err(_) => state.available.store(false, Ordering::SeqCst),
            }
        }

        if let Some(bytes) = cached_folder_size_bytes(&install_location) {
            let kb = (bytes / 1024) as i64;
            target.estimated_size = FileSize::new(kb);
        }
    }

    fn required_value_names(&self) -> &'static [&'static str] {
        &["InstallLocation"]
    }
    fn requires_all_values(&self) -> bool {
        true
    }
    fn always_run(&self) -> bool {
        false
    }
    fn can_produce_value_names(&self) -> &'static [&'static str] {
        &["EstimatedSize"]
    }
    fn priority(&self) -> InfoAdderPriority {
        InfoAdderPriority::RunLast
    }
}

/// `EvGetSize(path)`.
fn ev_get_size(path: &str) -> Result<FileSize, String> {
    let full = full_path(path);
    let args = format!(
        "-size -a-d -size-leading-zero -no-digit-grouping -size-format 1 path:\"{full}\""
    );
    let output = start_helper_and_read_output(&args)?;
    let mut sum: i64 = 0;
    for line in output
        .lines()
        .map(|l| l.trim_end_matches('\r'))
        .filter(|l| !l.is_empty())
    {
        let first = line.split(' ').next().unwrap_or("");
        let value: i64 = first
            .parse()
            .map_err(|_| format!("invalid size line: {line}"))?;
        sum = sum.checked_add(value).ok_or("size overflow")?;
    }
    Ok(FileSize::from_bytes(sum))
}

fn start_helper_and_read_output(args: &str) -> Result<String, String> {
    let es_path = format!(
        "{}\\es.exe",
        UninstallToolsGlobalConfig::assembly_location().trim_end_matches(['\\', '/'])
    );
    if !Path::new(&es_path).is_file() {
        return Err("es.exe not found".to_string());
    }

    let mut command = Command::new(&es_path);
    // Raw command line: the filter arguments contain a quoted `path:"..."`.
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.raw_arg(args);
    }
    #[cfg(not(windows))]
    {
        for part in args.split_whitespace() {
            command.arg(part);
        }
    }
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .stdin(Stdio::null())
        .creation_flags_no_window()
        .spawn()
        .map_err(|e| e.to_string())?;

    // Drain both pipes on helper threads so a full pipe can't stall the child;
    // the 40 s deadline is enforced by polling the output thread's completion.
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let out_handle = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut s) = stdout {
            use std::io::Read;
            let _ = s.read_to_end(&mut buf);
        }
        buf
    });
    let err_handle = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut s) = stderr {
            use std::io::Read;
            let _ = s.read_to_end(&mut buf);
        }
        buf
    });

    let deadline = Instant::now() + Duration::from_secs(40);
    while !out_handle.is_finished() {
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err("es.exe appears to have hung".to_string());
        }
        std::thread::sleep(Duration::from_millis(10));
    }

    let out_bytes = out_handle.join().unwrap_or_default();
    let err_bytes = err_handle.join().unwrap_or_default();
    let status = child.wait().map_err(|e| e.to_string())?;
    if status.success() {
        return Ok(String::from_utf8_lossy(&out_bytes).into_owned());
    }
    let error_output = String::from_utf8_lossy(&err_bytes).trim().to_string();
    if error_output.is_empty() {
        Err("es.exe failed to connect to Everything".to_string())
    } else {
        Err(format!(
            "es.exe failed to connect to Everything: {error_output}"
        ))
    }
}

trait NoWindow {
    fn creation_flags_no_window(&mut self) -> &mut Self;
}

impl NoWindow for Command {
    fn creation_flags_no_window(&mut self) -> &mut Self {
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            self.creation_flags(0x0800_0000)
        }
        #[cfg(not(windows))]
        {
            self
        }
    }
}
