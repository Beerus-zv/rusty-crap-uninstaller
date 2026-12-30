//! Port of `UninstallTools/Factory/ConcurrentApplicationFactory.cs`.

use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use app_model::entry::ApplicationUninstallerEntry;
use app_model::progress::{ListGenerationCallback, ListGenerationProgress};

type FactoryMethod = dyn FnOnce(Option<&ListGenerationCallback>) -> Vec<ApplicationUninstallerEntry>
    + Send
    + 'static;

struct SharedProgress {
    cancelled: bool,
    parent_progress: Option<ListGenerationProgress>,
    callback: Option<ListGenerationCallback>,
    thread_last_report: Option<ListGenerationProgress>,
}

/// `ConcurrentApplicationFactory`: runs one factory on a worker thread and
/// forwards its progress reports to a parent progress object once the parent
/// is attached via `get_results`.
pub struct ConcurrentApplicationFactory {
    shared: Arc<Mutex<SharedProgress>>,
    results: Arc<Mutex<Option<Vec<ApplicationUninstallerEntry>>>>,
    cancelled: Arc<std::sync::atomic::AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl ConcurrentApplicationFactory {
    pub fn new(factory_method: Box<FactoryMethod>) -> Self {
        let shared = Arc::new(Mutex::new(SharedProgress {
            cancelled: false,
            parent_progress: None,
            callback: None,
            thread_last_report: None,
        }));
        let results: Arc<Mutex<Option<Vec<ApplicationUninstallerEntry>>>> =
            Arc::new(Mutex::new(None));
        let cancelled = Arc::new(std::sync::atomic::AtomicBool::new(false));

        let shared_for_thread = Arc::clone(&shared);
        let results_for_thread = Arc::clone(&results);
        let cancelled_for_thread = Arc::clone(&cancelled);

        let thread = std::thread::Builder::new()
            .name("ConcurrentGetUninstallerEntries".to_string())
            .spawn(move || {
                let progress_callback: ListGenerationCallback = {
                    let shared = Arc::clone(&shared_for_thread);
                    let cancelled = Arc::clone(&cancelled_for_thread);
                    Arc::new(move |report: &ListGenerationProgress| {
                        if cancelled.load(std::sync::atomic::Ordering::SeqCst) {
                            return Err(app_model::progress::WorkCancelled);
                        }
                        let mut guard = match shared.lock() {
                            Ok(g) => g,
                            Err(_) => return Ok(()),
                        };
                        if guard.cancelled {
                            return Err(app_model::progress::WorkCancelled);
                        }
                        if guard.parent_progress.is_none() {
                            guard.thread_last_report = Some(report.clone());
                        } else {
                            let mut parent = guard.parent_progress.clone().unwrap();
                            parent.inner = Some(Box::new(report.clone()));
                            if let Some(cb) = guard.callback.clone() {
                                // Ignore callback errors here; the join side
                                // reports cancellation through the flag.
                                let _ = cb(&parent);
                            }
                            guard.parent_progress = Some(parent);
                        }
                        Ok(())
                    })
                };

                let produced = factory_method(Some(&progress_callback));
                if let Ok(mut guard) = results_for_thread.lock() {
                    *guard = Some(produced);
                }
            })
            .expect("spawn ConcurrentGetUninstallerEntries");

        Self {
            shared,
            results,
            cancelled,
            thread: Some(thread),
        }
    }

    pub fn dispose(&mut self) {
        self.cancelled
            .store(true, std::sync::atomic::Ordering::SeqCst);
        if let Ok(mut guard) = self.shared.lock() {
            guard.cancelled = true;
        }
    }

    pub fn start(&mut self) {
        // Threads are started in `new`; `start` exists for API parity and
        // because a thread that is already running is harmless.
    }

    /// `GetResults(callback, parentProgress)`.
    pub fn get_results(
        &mut self,
        callback: &ListGenerationCallback,
        parent_progress: ListGenerationProgress,
    ) -> Result<Vec<ApplicationUninstallerEntry>, app_model::progress::WorkCancelled> {
        {
            let mut guard = self.shared.lock().unwrap();
            guard.parent_progress = Some(parent_progress);
            if let Some(last) = guard.thread_last_report.clone() {
                let mut parent = guard.parent_progress.clone().unwrap();
                parent.inner = Some(Box::new(last));
                callback(&parent)?;
                guard.parent_progress = Some(parent);
            }
            guard.callback = Some(callback.clone());
        }

        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }

        if self
            .cancelled
            .load(std::sync::atomic::Ordering::SeqCst)
        {
            return Err(app_model::progress::WorkCancelled);
        }

        Ok(self
            .results
            .lock()
            .ok()
            .and_then(|mut g| g.take())
            .unwrap_or_default())
    }
}

impl Drop for ConcurrentApplicationFactory {
    fn drop(&mut self) {
        self.dispose();
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}
