//! Port of `UninstallTools/Uninstaller/BulkUninstallTask.cs`.

use std::io::Write;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use app_model::config::UninstallToolsGlobalConfig;
use app_model::entry::ApplicationUninstallerEntry;
use app_model::uninstaller_type::UninstallerType;

use super::bulk_entry::{BulkUninstallEntry, RunUninstallerOptions};
use super::{BulkUninstallConfiguration, UninstallStatus};

const DAEMON_PIPE_NAME: &str = r"\\.\pipe\UninstallAutomatizerDaemon";

type StatusCallback = Arc<dyn Fn() + Send + Sync>;

#[derive(Default)]
struct DaemonState {
    process: Option<Child>,
    writer: Option<std::fs::File>,
}

/// `BulkUninstallTask`.
pub struct BulkUninstallTask {
    configuration: BulkUninstallConfiguration,
    all_uninstallers_list: Vec<Arc<BulkUninstallEntry>>,
    aborted: AtomicBool,
    finished: AtomicBool,
    concurrent_uninstaller_count: AtomicI32,
    one_loud_limit: AtomicBool,
    status_changed: Mutex<Option<StatusCallback>>,
    worker: Mutex<Option<JoinHandle<()>>>,
    daemon: Mutex<DaemonState>,
}

impl std::fmt::Debug for BulkUninstallTask {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BulkUninstallTask")
            .field("configuration", &self.configuration)
            .field("aborted", &self.aborted.load(Ordering::Relaxed))
            .field("finished", &self.finished.load(Ordering::Relaxed))
            .field(
                "concurrent_uninstaller_count",
                &self.concurrent_uninstaller_count.load(Ordering::Relaxed),
            )
            .field("one_loud_limit", &self.one_loud_limit.load(Ordering::Relaxed))
            .field("entries", &self.all_uninstallers_list.len())
            .finish()
    }
}

impl BulkUninstallTask {
    /// C# constructor: assigns `Id = index + 1` and rejects an empty list.
    pub fn new(
        task_list: Vec<Arc<BulkUninstallEntry>>,
        configuration: BulkUninstallConfiguration,
    ) -> Arc<Self> {
        assert!(!task_list.is_empty(), "Task list can't be empty");
        for (index, bulk_uninstall_entry) in task_list.iter().enumerate() {
            bulk_uninstall_entry.set_id(index as i32 + 1);
        }
        Arc::new(Self {
            configuration,
            all_uninstallers_list: task_list,
            aborted: AtomicBool::new(false),
            finished: AtomicBool::new(false),
            concurrent_uninstaller_count: AtomicI32::new(1),
            one_loud_limit: AtomicBool::new(true),
            status_changed: Mutex::new(None),
            worker: Mutex::new(None),
            daemon: Mutex::new(DaemonState::default()),
        })
    }

    pub fn aborted(&self) -> bool {
        self.aborted.load(Ordering::Relaxed)
    }

    pub fn set_aborted(&self, value: bool) {
        self.aborted.store(value, Ordering::Relaxed);
    }

    pub fn configuration(&self) -> BulkUninstallConfiguration {
        self.configuration
    }

    pub fn finished(&self) -> bool {
        self.finished.load(Ordering::Relaxed)
    }

    fn set_finished(&self, value: bool) {
        if self.finished.swap(value, Ordering::Relaxed) != value {
            if let Some(cb) = self.status_changed.lock().unwrap().clone() {
                cb();
            }
        }
    }

    pub fn all_uninstallers_list(&self) -> &[Arc<BulkUninstallEntry>] {
        &self.all_uninstallers_list
    }

    pub fn concurrent_uninstaller_count(&self) -> i32 {
        self.concurrent_uninstaller_count.load(Ordering::Relaxed)
    }

    pub fn set_concurrent_uninstaller_count(&self, value: i32) {
        self.concurrent_uninstaller_count
            .store(value.clamp(1, 1000), Ordering::Relaxed);
    }

    pub fn one_loud_limit(&self) -> bool {
        self.one_loud_limit.load(Ordering::Relaxed)
    }

    pub fn set_one_loud_limit(&self, value: bool) {
        self.one_loud_limit.store(value, Ordering::Relaxed);
    }

    pub fn set_on_status_changed(&self, callback: Option<StatusCallback>) {
        *self.status_changed.lock().unwrap() = callback;
    }

    /// `BulkUninstallTask.Dispose`.
    pub fn dispose(&self) {
        *self.status_changed.lock().unwrap() = None;
        self.finished.store(true, Ordering::Relaxed);
    }

    /// `BulkUninstallTask.Start`.
    pub fn start(self: &Arc<Self>) {
        {
            let mut worker_guard = self.worker.lock().unwrap();
            if let Some(handle) = worker_guard.as_ref() {
                // Wait up to 10 s for the previous worker to finish.
                let deadline = Instant::now() + Duration::from_secs(10);
                while !handle.is_finished() && Instant::now() < deadline {
                    std::thread::sleep(Duration::from_millis(10));
                }
                if !handle.is_finished() && !self.finished() {
                    return;
                }
                if handle.is_finished() {
                    if let Some(handle) = worker_guard.take() {
                        let _ = handle.join();
                    }
                } else {
                    // Detach the stale worker; C# proceeds without joining it.
                    let _ = worker_guard.take();
                }
            }

            self.aborted.store(false, Ordering::Relaxed);
            self.set_finished(false);

            let this = Arc::clone(self);
            let handle = std::thread::Builder::new()
                .name("RunBulkUninstall_Worker".to_string())
                .spawn(move || this.uninstall_worker_thread());
            match handle {
                Ok(handle) => *worker_guard = Some(handle),
                Err(e) => {
                    eprintln!("Failed to start RunBulkUninstall_Worker thread: {e}");
                    self.set_finished(true);
                }
            }
        }
    }

    fn notify_status_changed(&self) {
        if let Some(cb) = self.status_changed.lock().unwrap().clone() {
            cb();
        }
    }

    fn uninstall_worker_thread(self: Arc<Self>) {
        let target_list = &self.all_uninstallers_list;
        let configuration = self.configuration;

        if UninstallToolsGlobalConfig::use_quiet_uninstall_daemon()
            && configuration.prefer_quiet
            && target_list.iter().any(|x| x.is_silent_possible())
        {
            self.start_automation_daemon();
        }

        'start_of_loop: loop {
            while target_list.iter().any(|x| {
                x.current_status() == UninstallStatus::Waiting || x.is_running()
            }) {
                loop {
                    if self.aborted.load(Ordering::Relaxed) {
                        for x in target_list {
                            x.skip_waiting(false);
                        }
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(500));
                    let running_count = target_list.iter().filter(|x| x.is_running()).count() as i32;
                    if running_count < self.concurrent_uninstaller_count.load(Ordering::Relaxed) {
                        break;
                    }
                }

                let running: Vec<Arc<BulkUninstallEntry>> = target_list
                    .iter()
                    .filter(|x| x.current_status() == UninstallStatus::Uninstalling)
                    .cloned()
                    .collect();
                let running_types: Vec<UninstallerType> = running
                    .iter()
                    .map(|y| y.uninstaller_entry().uninstaller_kind)
                    .collect();
                let loud_blocked = self.one_loud_limit.load(Ordering::Relaxed)
                    && running.iter().any(|y| !y.is_silent_possible());

                let result = target_list.iter().find(|x| {
                    if x.current_status() != UninstallStatus::Waiting
                        || (loud_blocked && !x.is_silent_possible())
                    {
                        return false;
                    }
                    if check_for_type_collisions(
                        x.uninstaller_entry().uninstaller_kind,
                        &running_types,
                    ) {
                        return false;
                    }
                    let running_entries: Vec<&ApplicationUninstallerEntry> =
                        running.iter().map(|y| y.uninstaller_entry()).collect();
                    if check_for_advanced_collisions(x.uninstaller_entry(), &running_entries) {
                        return false;
                    }
                    true
                })
                .cloned();

                if let Some(result) = result {
                    let _ = result.run_uninstaller(RunUninstallerOptions {
                        auto_kill_stuck_quiet: configuration.auto_kill_stuck_quiet,
                        retry_failed_quiet: configuration.retry_failed_quiet,
                        prefer_quiet: configuration.prefer_quiet,
                        simulate: configuration.simulate,
                        owner: Arc::clone(&self),
                    });
                    // Fire the event now so the interface can be updated.
                    self.notify_status_changed();
                }
            }

            if target_list
                .iter()
                .any(|x| x.current_status() == UninstallStatus::Paused)
            {
                std::thread::sleep(Duration::from_millis(100));
                continue 'start_of_loop;
            }
            break;
        }

        self.stop_automation_daemon();
        self.set_finished(true);
    }

    fn stop_automation_daemon(&self) {
        let mut daemon = self.daemon.lock().unwrap();
        let mut failed = false;
        if let Some(writer) = daemon.writer.as_mut() {
            if writeln!(writer, "stop").is_err() {
                failed = true;
            }
        }
        daemon.writer = None;

        if let Some(child) = daemon.process.as_mut() {
            let deadline = Instant::now() + Duration::from_millis(7000);
            loop {
                match child.try_wait() {
                    Ok(Some(_)) => break,
                    Ok(None) => {
                        if Instant::now() >= deadline {
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(25));
                    }
                    Err(_) => {
                        failed = true;
                        break;
                    }
                }
            }
            if failed || matches!(child.try_wait(), Ok(None)) {
                eprintln!("Failed to peacefully close automatizer daemon");
                let _ = child.kill();
            }
        }
        daemon.process = None;
    }

    fn start_automation_daemon(&self) {
        if !UninstallToolsGlobalConfig::uninstaller_automatizer_exists() {
            UninstallToolsGlobalConfig::set_use_quiet_uninstall_daemon(false);
            return;
        }
        let path = UninstallToolsGlobalConfig::uninstaller_automatizer_path();
        let child = Command::new(path)
            .arg("/d")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        match child {
            Ok(child) => {
                self.daemon.lock().unwrap().process = Some(child);
            }
            Err(e) => {
                UninstallToolsGlobalConfig::set_use_quiet_uninstall_daemon(false);
                eprintln!("Failed to start automatization daemon: {e}");
                return;
            }
        }

        // NamedPipeClientStream(".", "UninstallAutomatizerDaemon", Out).Connect(7000)
        let deadline = Instant::now() + Duration::from_millis(7000);
        let mut writer = None;
        let mut last_err = String::new();
        loop {
            match std::fs::OpenOptions::new()
                .write(true)
                .open(DAEMON_PIPE_NAME)
            {
                Ok(file) => {
                    writer = Some(file);
                    break;
                }
                Err(e) => {
                    last_err = e.to_string();
                }
            }
            if Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }

        match writer {
            Some(file) => {
                self.daemon.lock().unwrap().writer = Some(file);
            }
            None => {
                UninstallToolsGlobalConfig::set_use_quiet_uninstall_daemon(false);
                eprintln!("Failed to connect to automatization daemon: {last_err}");
                self.stop_automation_daemon();
            }
        }
    }

    /// `BulkUninstallTask.SendProcessesToWatchToDeamon`.
    pub(crate) fn send_processes_to_watch_to_daemon(&self, process_ids_to_automate: &[u32]) {
        let mut daemon = self.daemon.lock().unwrap();
        let Some(writer) = daemon.writer.as_mut() else {
            return;
        };
        for pid in process_ids_to_automate {
            let _ = writeln!(writer, "{pid}");
            let _ = writer.flush();
        }
    }
}

fn check_for_advanced_collisions(
    target: &ApplicationUninstallerEntry,
    running: &[&ApplicationUninstallerEntry],
) -> bool {
    let target_publisher = target.publisher_trimmed();
    if running
        .iter()
        .any(|x| x.publisher_trimmed().eq_ignore_ascii_case(&target_publisher))
    {
        return true;
    }

    let target_location = target.install_location().unwrap_or("");
    if !target_location.is_empty() {
        let target_lower = target_location.to_lowercase();
        if running.iter().any(|x| {
            let loc = x.install_location().unwrap_or("");
            if loc.is_empty() {
                return false;
            }
            let x_lower = loc.to_lowercase();
            x_lower.starts_with(&target_lower) || target_lower.starts_with(&x_lower)
        }) {
            return true;
        }
    }

    if target.uninstaller_kind == UninstallerType::Msiexec {
        let processes = crate::uninstaller::process::get_processes_by_name("msiexec");
        if processes.len() > 1 {
            return true;
        }
    }

    false
}

fn check_for_type_collisions(
    target: UninstallerType,
    running: &[UninstallerType],
) -> bool {
    let target = match target {
        // Might cause collisions with Msiexec, don't run concurrently
        UninstallerType::Msiexec
        | UninstallerType::InstallShield
        | UninstallerType::SdbInst
        | UninstallerType::WindowsFeature
        | UninstallerType::WindowsUpdate
        | UninstallerType::Unknown
        // Chocolatey can use app's original uninstaller, so it's essentially unknown
        | UninstallerType::Chocolatey
        // Scripts can do many things that could interfere
        | UninstallerType::PowerShell => UninstallerType::Msiexec,

        // Can be ran concurrently
        UninstallerType::InnoSetup
        | UninstallerType::Steam
        | UninstallerType::Nsis
        | UninstallerType::StoreApp
        | UninstallerType::SimpleDelete => target,
        _ => UninstallerType::Msiexec,
    };

    for &item in running {
        let x = match item {
            UninstallerType::InstallShield
            | UninstallerType::WindowsFeature
            | UninstallerType::SdbInst
            | UninstallerType::Unknown => UninstallerType::Msiexec,
            other => other,
        };
        if x == target {
            return true;
        }
    }

    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bulk_entry(name: &str, kind: UninstallerType) -> Arc<BulkUninstallEntry> {
        let mut entry = ApplicationUninstallerEntry::new();
        entry.set_raw_display_name(Some(name));
        entry.uninstaller_kind = kind;
        Arc::new(BulkUninstallEntry::new(
            entry,
            true,
            UninstallStatus::Waiting,
        ))
    }

    #[test]
    fn constructor_assigns_ids_and_clamps_concurrency() {
        let list = vec![
            bulk_entry("a", UninstallerType::Nsis),
            bulk_entry("b", UninstallerType::Nsis),
        ];
        let task = BulkUninstallTask::new(list.clone(), BulkUninstallConfiguration::default());
        assert_eq!(list[0].id(), 1);
        assert_eq!(list[1].id(), 2);
        task.set_concurrent_uninstaller_count(5000);
        assert_eq!(task.concurrent_uninstaller_count(), 1000);
        task.set_concurrent_uninstaller_count(-3);
        assert_eq!(task.concurrent_uninstaller_count(), 1);
        assert_eq!(task.all_uninstallers_list().len(), 2);
    }

    #[test]
    #[should_panic(expected = "Task list can't be empty")]
    fn constructor_rejects_empty_list() {
        let _ = BulkUninstallTask::new(Vec::new(), BulkUninstallConfiguration::default());
    }

    #[test]
    fn type_collisions_match_csharp() {
        use UninstallerType::*;
        assert!(check_for_type_collisions(Msiexec, &[InstallShield]));
        // Running side only folds InstallShield/WindowsFeature/SdbInst/Unknown.
        assert!(check_for_type_collisions(Chocolatey, &[WindowsFeature]));
        assert!(!check_for_type_collisions(Chocolatey, &[WindowsUpdate]));
        assert!(check_for_type_collisions(PowerShell, &[Unknown]));
        assert!(check_for_type_collisions(Unknown, &[Msiexec]));
        assert!(!check_for_type_collisions(Nsis, &[InnoSetup, Steam]));
        assert!(check_for_type_collisions(Nsis, &[Nsis]));
        assert!(!check_for_type_collisions(InnoSetup, &[Msiexec]));
        assert!(check_for_type_collisions(StoreApp, &[StoreApp]));
    }

    #[test]
    fn advanced_collisions_publisher_and_location() {
        use UninstallerType::*;
        let mut a = ApplicationUninstallerEntry::new();
        a.publisher = Some("Acme Corp".to_string());
        a.set_install_location(Some("C:\\Program Files\\Acme"));
        let mut b = ApplicationUninstallerEntry::new();
        b.publisher = Some("Other".to_string());
        b.set_install_location(Some("C:\\Program Files\\Acme\\Sub"));
        let mut c = ApplicationUninstallerEntry::new();
        c.publisher = Some("acme".to_string());
        c.set_install_location(Some("D:\\Else"));
        assert!(check_for_advanced_collisions(&a, &[&b]));
        assert!(check_for_advanced_collisions(&a, &[&c]));
        let mut d = ApplicationUninstallerEntry::new();
        d.publisher = Some("Nobody".to_string());
        assert!(!check_for_advanced_collisions(&a, &[&d]));
        let _ = Nsis;
    }

    #[test]
    fn aspect_getters_and_status_aspect() {
        let list = vec![bulk_entry("Demo", UninstallerType::Nsis)];
        let task = BulkUninstallTask::new(list.clone(), BulkUninstallConfiguration::default());
        assert_eq!(list[0].display_name_aspect(), "Demo");
        assert_eq!(list[0].is_silent_aspect(), "Yes");
        assert_eq!(list[0].status_aspect(), "Waiting");
        task.dispose();
        assert!(task.finished());
    }
}
