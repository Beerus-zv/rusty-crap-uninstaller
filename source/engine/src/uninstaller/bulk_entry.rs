//! Port of `UninstallTools/Uninstaller/BulkUninstallEntry.cs`.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use app_model::config::UninstallToolsGlobalConfig;
use app_model::entry::ApplicationUninstallerEntry;
use app_model::entry_tools;
use app_model::localisation;
use app_model::uninstaller_type::UninstallerType;
use kloc_tools::io::msi_tools;
use kloc_tools::tools::process_tools;

use super::manager;
use super::process;
use super::{BulkUninstallTask, UninstallError, UninstallStatus};

/// `BulkUninstallEntry.SkipCurrentLevel`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkipCurrentLevel {
    None = 0,
    Terminate,
    Skip,
}

/// `BulkUninstallEntry.RunUninstallerOptions` (internal in C#).
#[derive(Clone)]
pub struct RunUninstallerOptions {
    pub auto_kill_stuck_quiet: bool,
    pub retry_failed_quiet: bool,
    pub prefer_quiet: bool,
    pub simulate: bool,
    pub owner: Arc<BulkUninstallTask>,
}

impl std::fmt::Debug for RunUninstallerOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RunUninstallerOptions")
            .field("auto_kill_stuck_quiet", &self.auto_kill_stuck_quiet)
            .field("retry_failed_quiet", &self.retry_failed_quiet)
            .field("prefer_quiet", &self.prefer_quiet)
            .field("simulate", &self.simulate)
            .finish()
    }
}

#[derive(Debug)]
struct EntryState {
    current_status: UninstallStatus,
    current_error: Option<UninstallError>,
    finished: bool,
    skip_level: SkipCurrentLevel,
    can_retry: bool,
    worker_running: bool,
    worker: Option<JoinHandle<()>>,
}

/// `BulkUninstallEntry`.
#[derive(Debug)]
pub struct BulkUninstallEntry {
    state: Mutex<EntryState>,
    uninstaller_entry: ApplicationUninstallerEntry,
    is_silent_possible: AtomicBool,
    id: AtomicI32,
}

impl BulkUninstallEntry {
    pub fn new(
        uninstaller_entry: ApplicationUninstallerEntry,
        is_silent_possible: bool,
        starting_status: UninstallStatus,
    ) -> Self {
        Self {
            state: Mutex::new(EntryState {
                current_status: starting_status,
                current_error: None,
                finished: false,
                skip_level: SkipCurrentLevel::None,
                can_retry: true,
                worker_running: false,
                worker: None,
            }),
            uninstaller_entry,
            is_silent_possible: AtomicBool::new(is_silent_possible),
            id: AtomicI32::new(0),
        }
    }

    fn names_of_ignored_processes() -> &'static [String] {
        static NAMES: OnceLock<Vec<String>> = OnceLock::new();
        NAMES.get_or_init(|| {
            let mut out: Vec<String> = Vec::new();
            for s in kloc_tools::tools::windows_tools::get_installed_web_browsers() {
                let stem = std::path::Path::new(&s)
                    .file_stem()
                    .and_then(|x| x.to_str())
                    .unwrap_or("")
                    .to_string();
                if !stem.is_empty() && !out.contains(&stem) {
                    out.push(stem);
                }
            }
            if !out.iter().any(|x| x == "explorer") {
                out.push("explorer".to_string());
            }
            out
        })
    }

    pub fn uninstaller_entry(&self) -> &ApplicationUninstallerEntry {
        &self.uninstaller_entry
    }

    pub fn current_error(&self) -> Option<UninstallError> {
        self.state.lock().unwrap().current_error.clone()
    }

    pub fn current_status(&self) -> UninstallStatus {
        self.state.lock().unwrap().current_status
    }

    pub fn finished(&self) -> bool {
        self.state.lock().unwrap().finished
    }

    pub fn id(&self) -> i32 {
        self.id.load(Ordering::Relaxed)
    }

    pub fn set_id(&self, id: i32) {
        self.id.store(id, Ordering::Relaxed);
    }

    pub fn is_running(&self) -> bool {
        self.state.lock().unwrap().worker_running
    }

    pub fn is_silent_possible(&self) -> bool {
        self.is_silent_possible.load(Ordering::Relaxed)
    }

    pub fn set_is_silent_possible(&self, value: bool) {
        self.is_silent_possible.store(value, Ordering::Relaxed);
    }

    fn can_retry(&self) -> bool {
        self.state.lock().unwrap().can_retry
    }

    fn skip_level(&self) -> SkipCurrentLevel {
        self.state.lock().unwrap().skip_level
    }

    /// `BulkUninstallEntry.Reset`.
    pub fn reset(&self) {
        let mut s = self.state.lock().unwrap();
        s.current_error = None;
        s.current_status = UninstallStatus::Waiting;
        s.finished = false;
    }

    /// `BulkUninstallTask.DisplayNameAspectGetter`.
    pub fn display_name_aspect(&self) -> String {
        self.uninstaller_entry.display_name()
    }

    /// `BulkUninstallTask.IsSilentAspectGetter`.
    pub fn is_silent_aspect(&self) -> &'static str {
        if self.is_silent_possible() {
            "Yes"
        } else {
            "No"
        }
    }

    /// `BulkUninstallTask.StatusAspectGetter`.
    pub fn status_aspect(&self) -> String {
        let s = self.state.lock().unwrap();
        let name = s.current_status.localised_name().to_string();
        match &s.current_error {
            Some(e) => format!("{name} - {}", e.message()),
            None => name,
        }
    }

    /// `BulkUninstallEntry.RunUninstaller(RunUninstallerOptions)`.
    pub fn run_uninstaller(self: &Arc<Self>, options: RunUninstallerOptions) -> Result<(), String> {
        let mut s = self.state.lock().unwrap();
        if s.finished || s.worker_running || s.current_status != UninstallStatus::Waiting {
            return Ok(());
        }

        if self.uninstaller_entry.is_registered && !self.uninstaller_entry.reg_key_still_exists() {
            s.current_status = UninstallStatus::Completed;
            s.finished = true;
            return Ok(());
        }

        if self.uninstaller_entry.uninstaller_kind == UninstallerType::Msiexec {
            let uninstall_string = if self.is_silent_possible()
                && self.uninstaller_entry.quiet_uninstall_possible()
            {
                self.uninstaller_entry
                    .quiet_uninstall_string
                    .as_deref()
                    .unwrap_or("")
            } else {
                self.uninstaller_entry.uninstall_string()
            };

            if entry_tools::path_points_to_msi_exec(Some(uninstall_string))
                && msi_tools::msi_enum_products()
                    .iter()
                    .all(|g| *g != self.uninstaller_entry.bundle_provider_key)
            {
                s.current_status = UninstallStatus::Completed;
                s.finished = true;
                return Ok(());
            }
        }

        s.current_status = UninstallStatus::Uninstalling;
        s.worker_running = true;

        let entry = Arc::clone(self);
        let spawned = std::thread::Builder::new()
            .name("RunBulkUninstall_Worker".to_string())
            .spawn(move || uninstall_thread(entry, options));
        match spawned {
            Ok(handle) => {
                s.worker = Some(handle);
                Ok(())
            }
            Err(e) => {
                s.current_status = UninstallStatus::Failed;
                s.finished = true;
                s.worker_running = false;
                Err(e.to_string())
            }
        }
    }

    /// `BulkUninstallEntry.SkipWaiting(bool terminate)`.
    pub fn skip_waiting(&self, terminate: bool) {
        let mut s = self.state.lock().unwrap();
        if s.finished {
            return;
        }
        if !s.worker_running && s.current_status == UninstallStatus::Waiting {
            s.current_status = UninstallStatus::Skipped;
        }
        // Do not allow skipping of Msiexec uninstallers because they will hold up
        // the rest of Msiexec uninstallers in the task
        if s.current_status == UninstallStatus::Uninstalling
            && self.uninstaller_entry.uninstaller_kind == UninstallerType::Msiexec
            && !terminate
        {
            return;
        }
        s.skip_level = if terminate {
            SkipCurrentLevel::Terminate
        } else {
            SkipCurrentLevel::Skip
        };
    }

    /// `BulkUninstallEntry.ForceFinished`.
    pub fn force_finished(&self) {
        let should_terminate = {
            let mut s = self.state.lock().unwrap();
            if s.finished {
                return;
            }
            if s.worker_running
                && s.current_status == UninstallStatus::Uninstalling
                && self.uninstaller_entry.uninstaller_kind == UninstallerType::Msiexec
            {
                true
            } else {
                s.current_status = UninstallStatus::Completed;
                s.finished = true;
                false
            }
        };
        if should_terminate {
            // Re-entrant in C# (Monitor); release the lock before calling.
            self.skip_waiting(true);
        }
    }

    /// `BulkUninstallEntry.Pause`.
    pub fn pause(&self) {
        let mut s = self.state.lock().unwrap();
        if s.current_status == UninstallStatus::Waiting {
            s.current_status = UninstallStatus::Paused;
        }
    }

    /// `BulkUninstallEntry.Resume`.
    pub fn resume(&self) {
        let mut s = self.state.lock().unwrap();
        if s.current_status == UninstallStatus::Paused {
            s.current_status = UninstallStatus::Waiting;
        }
    }
}

// ---------------------------------------------------------------------------
// Worker thread
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
struct PerfSample {
    pid: u32,
    cpu: u64,
    io: u64,
    at: Instant,
}

fn cleanup_dead_processes(
    watched: &[u32],
    snapshot: &HashMap<u32, String>,
    running_process_ids: &HashSet<u32>,
) -> Vec<u32> {
    let ignored = BulkUninstallEntry::names_of_ignored_processes();
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for &pid in watched {
        if !seen.insert(pid) {
            continue;
        }
        let Some(name) = snapshot.get(&pid) else {
            continue;
        };
        if ignored.iter().any(|n| name.eq_ignore_ascii_case(n)) {
            continue;
        }
        if running_process_ids.contains(&pid) {
            continue;
        }
        out.push(pid);
    }
    out
}

fn find_and_add_processes_to_watch(
    watched: &mut Vec<u32>,
    install_location: &str,
    snapshot: &[(u32, String)],
    original_ids: &HashSet<u32>,
) {
    let install_lower = install_location.to_lowercase();
    for &(pid, _) in snapshot {
        if original_ids.contains(&pid) {
            continue;
        }
        let matched = match process::main_module_file_name(pid) {
            Some(f) if f.to_lowercase().contains(&install_lower) => true,
            _ => process::get_command_line(pid)
                .map(|c| c.to_lowercase().contains(&install_lower))
                .unwrap_or(false),
        };
        if matched {
            watched.push(pid);
        }
    }
}

fn safe_get_process_ids(watched: &[u32]) -> Vec<u32> {
    let mut out = Vec::new();
    for &pid in watched {
        if process::has_main_window(pid) {
            out.push(pid);
        }
    }
    out
}

fn safe_get_process_names(watched: &[u32], snapshot: &HashMap<u32, String>) -> Vec<String> {
    let mut out = Vec::new();
    for &pid in watched {
        if let Some(name) = snapshot.get(&pid) {
            if !name.is_empty() {
                out.push(name.clone());
            }
        }
    }
    out
}

fn kill_processes(watched: &[u32]) {
    for &pid in watched {
        let _ = kloc_tools::extensions::process_ext::kill_pid(pid);
    }
}

/// Approximates `PerformanceCounter("Process", "% Processor Time")` and
/// `"IO Data Bytes/sec"` with `GetProcessTimes` / `GetProcessIoCounters`.
fn test_uninstaller_for_stalls(
    child_process_names: &[String],
    buffer: &mut HashMap<String, PerfSample>,
    snapshot: &[(u32, String)],
) -> bool {
    // Drop counters for processes that are gone.
    buffer.retain(|k, _| child_process_names.iter().any(|n| n == k));

    for name in child_process_names {
        if buffer.contains_key(name) {
            continue;
        }
        let Some((pid, _)) = snapshot
            .iter()
            .find(|(_, n)| n.eq_ignore_ascii_case(name))
        else {
            continue;
        };
        if let Some((cpu, io)) = process::process_cpu_and_io(*pid) {
            buffer.insert(
                name.clone(),
                PerfSample {
                    pid: *pid,
                    cpu,
                    io,
                    at: Instant::now(),
                },
            );
        }
    }

    // Let the counters gather some data
    std::thread::sleep(Duration::from_millis(1100));

    let processors = process::processor_count() as f64;
    let mut any_working: Option<bool> = None;
    let keys: Vec<String> = buffer.keys().cloned().collect();
    for key in keys {
        let Some(sample) = buffer.get(&key).copied() else {
            continue;
        };
        let Some((cpu, io)) = process::process_cpu_and_io(sample.pid) else {
            buffer.remove(&key);
            continue;
        };
        let elapsed = sample.at.elapsed().as_secs_f64();
        if elapsed <= 0.0 {
            continue;
        }
        // CPU time is in 100ns units.
        let cpu_delta = cpu.saturating_sub(sample.cpu) as f64 / 10_000_000.0;
        let io_delta = io.saturating_sub(sample.io) as f64;
        let c0 = cpu_delta / elapsed * 100.0 / processors;
        let c1 = io_delta / elapsed;

        buffer.insert(
            key,
            PerfSample {
                pid: sample.pid,
                cpu,
                io,
                at: Instant::now(),
            },
        );

        // Check if process seems to be doing anything. Use 1% for CPU and 10KB for I/O
        if c0 <= 1.0 && c1 <= 10240.0 {
            any_working = Some(false);
        } else {
            any_working = Some(true);
            break;
        }
    }

    // Only return true if we had at least one process to test and it tested negatively
    matches!(any_working, Some(false))
}

fn uninstall_thread(entry: Arc<BulkUninstallEntry>, options: RunUninstallerOptions) {
    let mut error: Option<UninstallError> = None;
    let mut retry = false;

    let outcome: Result<(), UninstallError> = (|| {
        let snapshot_vec = process::snapshot_processes();
        let running_process_ids: HashSet<u32> = snapshot_vec.iter().map(|(p, _)| *p).collect();

        let spawned = manager::run_uninstaller_with(
            &entry.uninstaller_entry,
            options.prefer_quiet,
            options.simulate,
            entry.can_retry(),
        )?;

        // Can be null during simulation
        let Some(uninstaller) = spawned else {
            return Ok(());
        };

        if options.prefer_quiet && entry.uninstaller_entry.quiet_uninstall_possible() {
            let _ = uninstaller.set_priority_below_normal();
        }

        let check_counters = options.prefer_quiet
            && options.auto_kill_stuck_quiet
            && entry.uninstaller_entry.quiet_uninstall_possible();

        let mut watched_processes: Vec<u32> = vec![uninstaller.pid()];
        let mut previous_watched_process_ids: Vec<u32> = Vec::new();
        let mut idle_counter: i32 = 0;
        let mut perf_buffer: HashMap<String, PerfSample> = HashMap::new();

        loop {
            if entry.skip_level() == SkipCurrentLevel::Skip {
                break;
            }

            // Expand to child processes of everything watched so far. New
            // entries are picked up next iteration, matching the lazily-grown
            // C# List iteration.
            let snapshot_vec = process::snapshot_processes();
            let snapshot: HashMap<u32, String> = snapshot_vec.iter().cloned().collect();

            let mut children: Vec<u32> = Vec::new();
            for &wp in &watched_processes {
                children.extend(process_tools::get_child_processes(wp));
            }
            watched_processes.extend(children);

            if entry.uninstaller_entry.uninstaller_kind == UninstallerType::Msiexec {
                for wp in process::get_processes_by_name("msiexec") {
                    watched_processes.extend(process_tools::get_child_processes(wp));
                }
            }

            watched_processes = cleanup_dead_processes(
                &watched_processes,
                &snapshot,
                &running_process_ids,
            );

            // We are done when the entry process and all of its spawns exit.
            if watched_processes.is_empty() {
                let install_location = entry
                    .uninstaller_entry
                    .install_location()
                    .unwrap_or("")
                    .to_string();
                if install_location.is_empty() {
                    break;
                }
                find_and_add_processes_to_watch(
                    &mut watched_processes,
                    &install_location,
                    &snapshot_vec,
                    &running_process_ids,
                );
                if watched_processes.is_empty() {
                    break;
                }
            }

            // Only try to automate first try.
            if entry.is_silent_possible()
                && UninstallToolsGlobalConfig::use_quiet_uninstall_daemon()
                && entry.can_retry()
            {
                let quiet_str = entry
                    .uninstaller_entry
                    .quiet_uninstall_string
                    .as_deref()
                    .unwrap_or("");
                let app_location = UninstallToolsGlobalConfig::app_location();
                if !manager::quiet_uninstaller_is_cli(&entry.uninstaller_entry)
                    && !quiet_str
                        .to_lowercase()
                        .contains(&app_location.to_lowercase())
                {
                    let process_ids = safe_get_process_ids(&watched_processes);
                    let to_send: Vec<u32> = process_ids
                        .iter()
                        .copied()
                        .filter(|id| !previous_watched_process_ids.contains(id))
                        .collect();
                    options.owner.send_processes_to_watch_to_daemon(&to_send);
                    previous_watched_process_ids = process_ids;
                }
            }

            // Check for deadlocks during silent uninstall.
            if check_counters {
                let process_names = safe_get_process_names(&watched_processes, &snapshot);

                if test_uninstaller_for_stalls(&process_names, &mut perf_buffer, &snapshot_vec) {
                    idle_counter += 1;
                } else {
                    idle_counter = 0;
                }

                // Kill the uninstaller (and children) if they were idle/stalled for too long
                if idle_counter > 30 {
                    kill_processes(&watched_processes);
                    return Err(UninstallError::Io(
                        localisation::UNINSTALL_ERROR_UNINSTALLER_TIMED_OUT.to_string(),
                    ));
                }
            } else {
                std::thread::sleep(Duration::from_millis(1000));
            }

            if entry.skip_level() == SkipCurrentLevel::Terminate {
                if entry.uninstaller_entry.uninstaller_kind == UninstallerType::Msiexec {
                    watched_processes.extend(process::get_processes_by_name("Msiexec"));
                }
                kill_processes(&watched_processes);
                break;
            }
        }

        if entry.skip_level() == SkipCurrentLevel::None {
            let exit_var = uninstaller.exit_code().unwrap_or(0);
            if exit_var != 0 {
                let kind = entry.uninstaller_entry.uninstaller_kind;
                if kind == UninstallerType::Msiexec && exit_var == 1602 {
                    // 1602 ERROR_INSTALL_USEREXIT - The user has cancelled the installation.
                    entry.set_skip_level(SkipCurrentLevel::Skip);
                } else if kind == UninstallerType::Nsis && (exit_var == 1 || exit_var == 2) {
                    // 1 - Installation aborted by user (cancel button)
                    // 2 - Installation aborted by script
                    entry.set_skip_level(SkipCurrentLevel::Skip);
                } else if kind == UninstallerType::Nsis && exit_var == 1627 {
                    // Nsis OK return code
                } else if kind == UninstallerType::SimpleDelete && exit_var == 1 {
                    entry.set_skip_level(SkipCurrentLevel::Skip);
                } else if exit_var == -1073741510 {
                    // 0xC000013A - terminated as a result of CTRL+C
                    entry.set_skip_level(SkipCurrentLevel::Terminate);
                } else {
                    match exit_var {
                        2 => {
                            return Err(UninstallError::Other(
                                "The system cannot find the file specified. Indicates that the file can not be found in specified location.".to_string(),
                            ));
                        }
                        3 => {
                            return Err(UninstallError::Other(
                                "The system cannot find the path specified. Indicates that the specified path can not be found.".to_string(),
                            ));
                        }
                        5 => {
                            return Err(UninstallError::Other(
                                "Access is denied. Indicates that user has no access right to specified resource.".to_string(),
                            ));
                        }
                        9009 => {
                            return Err(UninstallError::Other(
                                "Program is not recognized as an internal or external command, operable program or batch file.".to_string(),
                            ));
                        }
                        -2147024846 => {
                            return Err(UninstallError::Other(
                                "0x80070032 - This app is part of Windows and cannot be uninstalled on a per-user basis.".to_string(),
                            ));
                        }
                        _ => {
                            if options.retry_failed_quiet
                                || (kind == UninstallerType::Nsis && !options.prefer_quiet)
                            {
                                retry = true;
                            }
                            return Err(UninstallError::Io(format!(
                                "{}{}",
                                localisation::UNINSTALL_ERROR_UNINSTALLER_RETURNED_CODE,
                                exit_var
                            )));
                        }
                    }
                }
            }
        }
        Ok(())
    })();

    if let Err(e) = outcome {
        error = Some(e);
    }

    // Take care of the aftermath
    {
        let mut s = entry.state.lock().unwrap();
        if s.skip_level != SkipCurrentLevel::None {
            s.skip_level = SkipCurrentLevel::None;
            s.current_status = UninstallStatus::Skipped;
            s.current_error = Some(UninstallError::Cancelled(
                localisation::MANAGER_ERROR_SKIPPED.to_string(),
            ));
        } else if let Some(e) = error {
            s.current_status = UninstallStatus::Failed;
            s.current_error = Some(e);
        } else {
            s.current_status = UninstallStatus::Completed;
        }

        if retry && s.can_retry {
            s.current_status = UninstallStatus::Waiting;
            s.can_retry = false;
        } else {
            s.finished = true;
        }
        s.worker_running = false;
    }
}

impl BulkUninstallEntry {
    fn set_skip_level(&self, level: SkipCurrentLevel) {
        self.state.lock().unwrap().skip_level = level;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_localised_and_aspect() {
        let entry = ApplicationUninstallerEntry::new();
        let bulk = BulkUninstallEntry::new(entry, true, UninstallStatus::Waiting);
        assert_eq!(bulk.current_status(), UninstallStatus::Waiting);
        assert_eq!(bulk.status_aspect(), "Waiting");
        assert_eq!(bulk.is_silent_aspect(), "Yes");
        bulk.pause();
        assert_eq!(bulk.current_status(), UninstallStatus::Paused);
        bulk.resume();
        assert_eq!(bulk.current_status(), UninstallStatus::Waiting);
        bulk.skip_waiting(false);
        assert_eq!(bulk.current_status(), UninstallStatus::Skipped);
        bulk.reset();
        assert_eq!(bulk.current_status(), UninstallStatus::Waiting);
    }

    #[test]
    fn ignored_processes_contains_explorer() {
        let names = BulkUninstallEntry::names_of_ignored_processes();
        assert!(names.iter().any(|n| n == "explorer"));
    }

    #[test]
    fn cleanup_filters_dead_ignored_and_original() {
        let mut snapshot = HashMap::new();
        snapshot.insert(10, "explorer".to_string());
        snapshot.insert(11, "app".to_string());
        snapshot.insert(12, "child".to_string());
        let originals: HashSet<u32> = [12].into_iter().collect();
        let out = cleanup_dead_processes(&[10, 11, 12, 13, 11], &snapshot, &originals);
        assert_eq!(out, vec![11]);
    }
}
